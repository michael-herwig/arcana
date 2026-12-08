//! The relay: a session's own pages and socket on its session origin, and the
//! input envelopes that leave the browser for the session.
//!
//! The surface these tests drive: `Relay::new(state, sessions, grants,
//! settings)` over the registry's `SessionTable`, `Relay::router()` for the
//! routes of a session host (the session is named by the `SessionHost`
//! extension the host dispatch sets), `Relay::drain()`, and `Relay` as the
//! `Revoke` the pairing module closes sockets through. `Grants` is what the
//! overview's `hex_gs` store answers: the pairing a cookie value holds on one
//! session. The session's answer to an input POST is an ack body with status
//! 200, or the error object of a refusal with its HTTP status.
//!
//! The router runs behind `origin::checked` on a real listener, so the
//! checks and headers every response carries are the ones a browser meets.
//! Sessions are the kit's `FakeSession` where its fixed JSON answers do, and
//! an axum stand-in where a test needs headers, content types, a socket or
//! a receipt that verifies. Cookies, secrets and keys are made at run time.
//! The browser's socket is a blocking client on its own thread of the
//! runtime; no test sleeps.

use std::sync::Arc;
use std::time::Duration;

use hex::gate::proto::{AuditEvent, Delivery};
use hex::gate_daemon::control::REGISTRATION_TTL;
use hex::gate_daemon::relay::Settings;
use hex_testkit::gate::{FakeSession, Reply, SessionSpec, sha256_hex};
use serde_json::{Value, json};

#[path = "gate_common/mod.rs"]
mod common;

#[cfg(test)]
mod support {
    use std::collections::HashSet;
    use std::io;
    use std::net::{Ipv4Addr, TcpStream};
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
    use std::time::{Duration, Instant};

    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
    use axum::extract::{Request, State};
    use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
    use axum::response::{IntoResponse, Response};
    use axum::routing::get;
    use base64::Engine as _;
    use base64::prelude::BASE64_URL_SAFE_NO_PAD as B64;
    use hex::gate::envelope::TYPE_INPUT;
    use hex::gate::proto::{
        self, Api, AuditEvent, AuditLine, Client, Delivery, InputBody, InputRequest,
        RegisterRequest, RelayEntry, SignedOutcome,
    };
    use hex::gate::trust::{Pin, Trust, load_pin, load_trust};
    use hex::gate::verify::{Expect, Mode, verify};
    use hex::gate_daemon::control::{Clock, Control, SessionTable};
    use hex::gate_daemon::origin::{self, BindError, Limits, NoCredentials};
    use hex::gate_daemon::pair::{
        Opener, Os, Pairing, Platform, Settings as PairSettings, WallClock,
    };
    use hex::gate_daemon::relay::{Grant, Grants, Relay, Settings};
    use hex::gate_daemon::router::SessionHost;
    use hex::gate_daemon::state::{GateState, HostKind, StaticConfig};
    use hex_testkit::gate::{FakeSession, GateEnv, Recorded, now_secs, sha256_hex};
    use p256::ecdsa::SigningKey;
    use serde_json::{Value, json};
    use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
    use tokio::task::JoinHandle;
    use tokio::time::timeout;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::error::Error as WsError;
    use tokio_tungstenite::tungstenite::handshake::HandshakeError;
    use tokio_tungstenite::tungstenite::protocol::Message as ClientMessage;
    use tokio_tungstenite::tungstenite::{self, WebSocket as ClientSocket, client};
    use tower::ServiceExt;

    use crate::common::state_fakes::{Fakes, fakes};

    /// The longest a test waits for something that must happen.
    pub(crate) const GUARD: Duration = Duration::from_secs(10);
    /// How long a test waits before it calls a frame "not sent".
    pub(crate) const SILENCE: Duration = Duration::from_millis(300);
    pub(crate) const EPOCH: &str = "01J9ZEPOCH00000000000000AA";
    pub(crate) const SESSION: &str = "sess-1";
    const CONTROL_PORT: u16 = 41_731;

    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A secret that differs per label.
    pub(crate) fn data_of(frame: &str) -> Value {
        serde_json::from_str(frame).expect("a json frame")
    }

    /// Asserts nothing was recorded.
    pub(crate) fn assert_none<T: std::fmt::Debug>(items: &[T], what: &str) {
        assert_eq!(items.len(), 0, "{what}: {items:?}");
    }

    pub(crate) fn secret(label: &str) -> String {
        sha256_hex(format!("hex-gate.relay.test\0{label}").as_bytes())
    }

    // -----------------------------------------------------------------
    // Time, cookies
    // -----------------------------------------------------------------

    /// A clock the test moves by hand.
    pub(crate) struct ManualClock {
        base: Instant,
        offset: Mutex<Duration>,
    }

    impl ManualClock {
        fn new() -> Self {
            Self {
                base: Instant::now(),
                offset: Mutex::new(Duration::ZERO),
            }
        }

        pub(crate) fn advance(&self, by: Duration) {
            *lock(&self.offset) += by;
        }
    }

    impl Clock for ManualClock {
        fn now(&self) -> Instant {
            self.base + *lock(&self.offset)
        }
    }

    pub(crate) struct FixedClock;

    impl WallClock for FixedClock {
        fn now_ms(&self) -> u64 {
            1_800_000_000_000
        }
    }

    struct NoBrowser;

    impl Opener for NoBrowser {
        fn open(&self, _file: &Path) -> io::Result<()> {
            Ok(())
        }
    }

    /// The `hex_gs` values that are live: `(server_id, value, pairing)`.
    #[derive(Default)]
    pub(crate) struct Cookies {
        rows: Mutex<Vec<(String, String, String)>>,
        count: AtomicU64,
    }

    impl Cookies {
        pub(crate) fn mint(&self, server_id: &str, pairing: &str) -> String {
            let n = self.count.fetch_add(1, Ordering::SeqCst);
            let value = sha256_hex(
                format!("hex-gate.relay.cookie\0{server_id}\0{pairing}\0{n}").as_bytes(),
            );
            lock(&self.rows).push((server_id.to_owned(), value.clone(), pairing.to_owned()));
            value
        }

        pub(crate) fn revoke(&self, value: &str) {
            lock(&self.rows).retain(|(_, live, _)| live != value);
        }
    }

    impl Grants for Cookies {
        fn grant(&self, server_id: &str, value: &str) -> Option<Grant> {
            lock(&self.rows)
                .iter()
                .find(|(id, live, _)| id == server_id && live == value)
                .map(|(_, _, pairing)| Grant {
                    pairing: pairing.clone(),
                })
        }
    }

    // -----------------------------------------------------------------
    // The session stand-in
    // -----------------------------------------------------------------

    /// What the stand-in answers.
    pub(crate) struct Page {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
        hang: bool,
    }

    impl Page {
        pub(crate) fn new(status: u16, content_type: &str, body: &[u8]) -> Self {
            Self::bare(status, body).with("Content-Type", content_type)
        }

        pub(crate) fn bare(status: u16, body: &[u8]) -> Self {
            Self {
                status,
                headers: Vec::new(),
                body: body.to_vec(),
                hang: false,
            }
        }

        pub(crate) fn json(status: u16, body: &Value) -> Self {
            Self::new(status, "application/json", body.to_string().as_bytes())
        }

        pub(crate) fn hang() -> Self {
            Self {
                hang: true,
                ..Self::bare(200, b"")
            }
        }

        pub(crate) fn with(mut self, name: &str, value: &str) -> Self {
            self.headers.push((name.to_owned(), value.to_owned()));
            self
        }
    }

    impl IntoResponse for Page {
        fn into_response(self) -> Response {
            let mut response = Response::new(Body::from(self.body));
            *response.status_mut() = StatusCode::from_u16(self.status).unwrap_or(StatusCode::OK);
            for (name, value) in self.headers {
                let name = HeaderName::from_bytes(name.as_bytes()).expect("header name");
                let value = HeaderValue::from_str(&value).expect("header value");
                response.headers_mut().append(name, value);
            }
            response
        }
    }

    pub(crate) fn error_page(status: u16, class: &str, message: &str) -> Page {
        Page::json(
            status,
            &json!({"error": {"class": class, "retryable": false, "message": message}}),
        )
    }

    fn action_id(call: &Recorded) -> String {
        proto::from_slice::<InputRequest>(&call.body).map_or_default(|request| request.action.id)
    }

    /// The ack a session answers an input with.
    pub(crate) fn ack_page(call: &Recorded) -> Page {
        Page::json(
            200,
            &json!({
                "schema_version": 1,
                "type": "ack",
                "re": action_id(call),
                "ok": true,
                "outcome": "applied",
            }),
        )
    }

    /// A refusal as the session answers it: the same ack with `ok` false and
    /// the error object, under the status of the error's class.
    pub(crate) fn refusal_page(call: &Recorded, status: u16, class: &str, message: &str) -> Page {
        Page::json(
            status,
            &json!({
                "schema_version": 1,
                "type": "ack",
                "re": action_id(call),
                "ok": false,
                "outcome": "not_applied",
                "error": {"class": class, "retryable": false, "message": message},
            }),
        )
    }

    type Script = dyn Fn(&Recorded) -> Page + Send + Sync;

    enum Cmd {
        Text(String),
        Close(u16),
        Kill,
    }

    /// One socket the relay opened to the session.
    pub(crate) struct UpSocket {
        frames: UnboundedReceiver<Message>,
        cmd: UnboundedSender<Cmd>,
        /// Text frames the relay has taken off the wire.
        sent: Arc<AtomicU64>,
        pub(crate) request: Recorded,
    }

    impl UpSocket {
        /// How many text frames the session socket has finished sending.
        pub(crate) fn delivered(&self) -> u64 {
            self.sent.load(Ordering::SeqCst)
        }

        /// Waits until the relay has let this socket go; false at `within`.
        pub(crate) async fn ended(&mut self, within: Duration) -> bool {
            timeout(within, async {
                while self.frames.recv().await.is_some() {}
            })
            .await
            .is_ok()
        }

        pub(crate) fn send(&self, text: &str) {
            self.cmd.send(Cmd::Text(text.to_owned())).ok();
        }

        pub(crate) fn close(&self, code: u16) {
            self.cmd.send(Cmd::Close(code)).ok();
        }

        /// The next text frame the relay sent.
        pub(crate) async fn text(&mut self) -> String {
            loop {
                match timeout(GUARD, self.frames.recv()).await {
                    Ok(Some(Message::Text(text))) => return text.as_str().to_owned(),
                    Ok(Some(_)) => {}
                    other => panic!("no text frame reached the session: {}", other.is_ok()),
                }
            }
        }

        /// Asserts that no frame reaches the session for a while; the socket
        /// ending is not a frame.
        pub(crate) async fn nothing(&mut self) {
            if let Ok(Some(_)) = timeout(SILENCE, self.frames.recv()).await {
                panic!("a frame reached the session");
            }
        }
    }

    struct Inner {
        server_id: String,
        secret: String,
        port: u16,
        lie: AtomicBool,
        log: Mutex<Vec<Recorded>>,
        script: Mutex<Arc<Script>>,
        sockets: UnboundedSender<UpSocket>,
        killers: Mutex<Vec<UnboundedSender<Cmd>>>,
    }

    /// A session server's `/gate/v1`: it answers the identity challenge, checks
    /// the bearer, records what it gets and answers as scripted.
    pub(crate) struct Upstream {
        inner: Arc<Inner>,
        accepted: UnboundedReceiver<UpSocket>,
        task: Option<JoinHandle<()>>,
    }

    fn pairs(headers: &HeaderMap) -> Vec<(String, String)> {
        headers
            .iter()
            .map(|(name, value)| {
                (
                    name.as_str().to_owned(),
                    String::from_utf8_lossy(value.as_bytes()).into_owned(),
                )
            })
            .collect()
    }

    async fn record(request: Request) -> Recorded {
        let (parts, body) = request.into_parts();
        let body = to_bytes(body, 1 << 20).await.unwrap_or_default();
        Recorded {
            method: parts.method.to_string(),
            path: parts.uri.path().to_owned(),
            query: parts.uri.query().unwrap_or_default().to_owned(),
            headers: pairs(&parts.headers),
            body: body.to_vec(),
        }
    }

    async fn plain(State(inner): State<Arc<Inner>>, request: Request) -> Response {
        let call = record(request).await;
        lock(&inner.log).push(call.clone());
        if call.method == "GET" && call.path == "/gate/v1/identity" {
            let challenge = call.query_param("challenge").unwrap_or_default();
            let key = if inner.lie.load(Ordering::SeqCst) {
                "not the secret"
            } else {
                inner.secret.as_str()
            };
            let proof =
                FakeSession::identity_proof(key, challenge, &inner.server_id, EPOCH, inner.port);
            return Page::json(
                200,
                &json!({
                    "schema_version": 1,
                    "server_id": inner.server_id,
                    "epoch": EPOCH,
                    "api": {"ws": 1, "hook": 1, "gate": 1},
                    "proof": proof,
                }),
            )
            .into_response();
        }
        if call.bearer() != Some(inner.secret.as_str()) {
            return error_page(401, "unauthorized", "no credential").into_response();
        }
        let script = Arc::clone(&lock(&inner.script));
        let page = script(&call);
        if page.hang {
            std::future::pending::<()>().await;
        }
        page.into_response()
    }

    async fn socket(
        State(inner): State<Arc<Inner>>,
        headers: HeaderMap,
        upgrade: WebSocketUpgrade,
    ) -> Response {
        let call = Recorded {
            method: "GET".to_owned(),
            path: "/gate/v1/c/ws/v1".to_owned(),
            query: String::new(),
            headers: pairs(&headers),
            body: Vec::new(),
        };
        lock(&inner.log).push(call.clone());
        if call.bearer() != Some(inner.secret.as_str()) {
            return error_page(401, "unauthorized", "no credential").into_response();
        }
        upgrade
            .protocols(["hex.console.v1"])
            .on_upgrade(move |socket| run_socket(inner, call, socket))
    }

    async fn run_socket(inner: Arc<Inner>, request: Recorded, mut socket: WebSocket) {
        let (cmd, mut commands) = unbounded_channel();
        let (frame_tx, frames) = unbounded_channel();
        let sent = Arc::new(AtomicU64::new(0));
        lock(&inner.killers).push(cmd.clone());
        inner
            .sockets
            .send(UpSocket {
                frames,
                cmd,
                sent: Arc::clone(&sent),
                request,
            })
            .ok();
        loop {
            tokio::select! {
                incoming = socket.recv() => match incoming {
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                    Some(Ok(message)) => {
                        frame_tx.send(message).ok();
                    }
                },
                command = commands.recv() => match command {
                    Some(Cmd::Text(text)) => {
                        if socket.send(Message::Text(text.into())).await.is_ok() {
                            sent.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                    Some(Cmd::Close(code)) => {
                        let frame = CloseFrame { code, reason: "".into() };
                        socket.send(Message::Close(Some(frame))).await.ok();
                    }
                    Some(Cmd::Kill) | None => return,
                },
            }
        }
    }

    impl Upstream {
        pub(crate) async fn start(server_id: &str, secret: &str) -> Self {
            let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .await
                .expect("an upstream port");
            let port = listener.local_addr().expect("its address").port();
            let (sockets, accepted) = unbounded_channel();
            let not_found: Arc<Script> = Arc::new(|_| error_page(404, "not_found", "no page"));
            let inner = Arc::new(Inner {
                server_id: server_id.to_owned(),
                secret: secret.to_owned(),
                port,
                lie: AtomicBool::new(false),
                log: Mutex::new(Vec::new()),
                script: Mutex::new(not_found),
                sockets,
                killers: Mutex::new(Vec::new()),
            });
            let app = Router::new()
                .route("/gate/v1/c/ws/v1", get(socket))
                .fallback(plain)
                .with_state(Arc::clone(&inner));
            let task = tokio::spawn(async move {
                axum::serve(listener, app).await.ok();
            });
            Self {
                inner,
                accepted,
                task: Some(task),
            }
        }

        pub(crate) fn port(&self) -> u16 {
            self.inner.port
        }

        pub(crate) fn script(&self, answer: impl Fn(&Recorded) -> Page + Send + Sync + 'static) {
            *lock(&self.inner.script) = Arc::new(answer);
        }

        /// From now on the identity proof is keyed with the wrong secret.
        pub(crate) fn lie(&self) {
            self.inner.lie.store(true, Ordering::SeqCst);
        }

        pub(crate) fn requests(&self) -> Vec<Recorded> {
            lock(&self.inner.log).clone()
        }

        pub(crate) fn calls(&self, method: &str, path: &str) -> Vec<Recorded> {
            self.requests()
                .into_iter()
                .filter(|call| call.method == method && call.path == path)
                .collect()
        }

        pub(crate) async fn accept(&mut self) -> UpSocket {
            timeout(GUARD, self.accepted.recv())
                .await
                .expect("the relay opens a socket")
                .expect("the upstream lives")
        }

        /// The process dies: sockets end with no close frame and the port closes.
        pub(crate) async fn kill(&mut self) {
            for cmd in lock(&self.inner.killers).iter() {
                cmd.send(Cmd::Kill).ok();
            }
            if let Some(task) = self.task.take() {
                task.abort();
                task.await.ok();
            }
        }
    }

    // -----------------------------------------------------------------
    // The daemon under test
    // -----------------------------------------------------------------

    pub(crate) struct Reply {
        pub(crate) status: u16,
        pub(crate) headers: HeaderMap,
        pub(crate) body: Vec<u8>,
    }

    impl Reply {
        pub(crate) fn header(&self, name: &str) -> Option<&str> {
            self.headers.get(name).and_then(|value| value.to_str().ok())
        }

        pub(crate) fn json(&self) -> Value {
            serde_json::from_slice(&self.body).unwrap_or(Value::Null)
        }

        pub(crate) fn class(&self) -> String {
            self.json()["error"]["class"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        }

        pub(crate) fn retry_after(&self) -> Option<u64> {
            self.json()["error"]["retry_after_seconds"].as_u64()
        }
    }

    pub(crate) struct Req {
        method: &'static str,
        server_id: String,
        path: String,
        cookie: Option<String>,
        headers: Vec<(String, String)>,
    }

    impl Req {
        pub(crate) fn get(server_id: &str, path: &str) -> Self {
            Self {
                method: "GET",
                server_id: server_id.to_owned(),
                path: path.to_owned(),
                cookie: None,
                headers: Vec::new(),
            }
        }

        pub(crate) fn method(mut self, method: &'static str) -> Self {
            self.method = method;
            self
        }

        pub(crate) fn cookie(mut self, value: &str) -> Self {
            self.cookie = Some(value.to_owned());
            self
        }

        pub(crate) fn h(mut self, name: &str, value: &str) -> Self {
            self.headers.push((name.to_owned(), value.to_owned()));
            self
        }
    }

    /// A browser on a session host: a real listener, the shell and the relay.
    pub(crate) struct Rig {
        pub(crate) env: GateEnv,
        pub(crate) fakes: Fakes,
        pub(crate) state: Arc<GateState>,
        pub(crate) clock: Arc<ManualClock>,
        pub(crate) cookies: Arc<Cookies>,
        pub(crate) relay: Arc<Relay>,
        pub(crate) port: u16,
        app: Router,
        control: Router,
        token: String,
        server: JoinHandle<io::Result<()>>,
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            self.server.abort();
        }
    }

    fn free_port() -> u16 {
        let held = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a free port");
        held.local_addr().expect("its address").port()
    }

    async fn bind_any() -> (origin::Listeners, u16) {
        for _ in 0..8 {
            let port = free_port();
            match origin::bind(port).await {
                Ok(listeners) => return (listeners, port),
                Err(BindError::PortInUse { .. }) => {}
                Err(error) => panic!("bind {port}: {error}"),
            }
        }
        panic!("no free port in 8 tries");
    }

    /// Sets what the host dispatch sets before a session route runs.
    async fn as_session_host(
        State(state): State<Arc<GateState>>,
        mut request: Request,
        next: axum::middleware::Next,
    ) -> Response {
        let kind = request
            .headers()
            .get("host")
            .and_then(|host| host.to_str().ok())
            .map_or(HostKind::Unknown, |host| state.hosts.classify(host));
        if let HostKind::Session(label) = &kind {
            request.extensions_mut().insert(SessionHost(label.clone()));
        }
        request.extensions_mut().insert(kind);
        next.run(request).await
    }

    impl Rig {
        pub(crate) async fn new() -> Self {
            Self::start(Settings::default()).await
        }

        pub(crate) async fn start(settings: Settings) -> Self {
            let (listeners, port) = bind_any().await;
            let env = GateEnv::new().expect("an environment");
            let config = StaticConfig {
                port,
                ..StaticConfig::default()
            };
            let (base, fakes) = fakes(config);
            fakes.forger.install(&env).expect("trust and pin");
            let clock = Arc::new(ManualClock::new());
            let table = Arc::new(SessionTable::new(clock.clone()));
            let mut state = (*base).clone();
            state.registry = table.clone();
            let state = Arc::new(state);
            let cookies = Arc::new(Cookies::default());
            let relay = Relay::new(
                Arc::clone(&state),
                Arc::clone(&table),
                cookies.clone(),
                settings,
            );
            let routed = Router::new().fallback_service(relay.router()).layer(
                axum::middleware::from_fn_with_state(Arc::clone(&state), as_session_host),
            );
            let app = origin::checked(routed, &state, Arc::new(NoCredentials));
            let server = tokio::spawn(origin::serve(
                listeners,
                app.clone(),
                Limits::default(),
                std::future::pending(),
            ));
            let token = secret("control-token");
            let control = Control::new(Arc::clone(&state), table, &token, CONTROL_PORT).router();
            Self {
                env,
                fakes,
                state,
                clock,
                cookies,
                relay,
                port,
                app,
                control,
                token,
                server,
            }
        }

        pub(crate) fn host(&self, server_id: &str) -> String {
            format!("s-{server_id}.hex-gate.localhost:{}", self.port)
        }

        pub(crate) async fn send(&self, req: Req) -> Reply {
            let host = self.host(&req.server_id);
            let mut builder = axum::http::Request::builder()
                .method(req.method)
                .uri(&req.path)
                .header("host", &host);
            if req.method != "GET" {
                builder = builder
                    .header("origin", format!("http://{host}"))
                    .header("sec-fetch-site", "same-origin");
            }
            if let Some(value) = &req.cookie {
                builder = builder.header("cookie", format!("hex_gs={value}"));
            }
            for (name, value) in &req.headers {
                builder = builder.header(name.as_str(), value.as_str());
            }
            let request = builder.body(Body::empty()).expect("a request");
            let Ok(response) = self.app.clone().oneshot(request).await;
            let (parts, body) = response.into_parts();
            let body = to_bytes(body, 1 << 24).await.expect("a body").to_vec();
            Reply {
                status: parts.status.as_u16(),
                headers: parts.headers,
                body,
            }
        }

        pub(crate) async fn fetch(&self, server_id: &str, path: &str, cookie: &str) -> Reply {
            self.send(Req::get(server_id, path).cookie(cookie)).await
        }

        async fn control_call(&self, path: &str, body: Vec<u8>) -> u16 {
            let request = axum::http::Request::builder()
                .method("POST")
                .uri(path)
                .header("host", format!("127.0.0.1:{CONTROL_PORT}"))
                .header("authorization", format!("Bearer {}", self.token))
                .header("content-type", "application/json")
                .body(Body::from(body))
                .expect("a control request");
            let Ok(response) = self.control.clone().oneshot(request).await;
            response.status().as_u16()
        }

        /// Registers a session; returns the control answer's status.
        pub(crate) async fn register(
            &self,
            server_id: &str,
            port: u16,
            gate_secret: &str,
            session_id: Option<&str>,
            gate_api: u32,
        ) -> u16 {
            let request = RegisterRequest {
                server_id: server_id.to_owned(),
                epoch: EPOCH.to_owned(),
                port,
                session_id: session_id.map(str::to_owned),
                worktree: "/work/tree".to_owned(),
                common_dir: "/work/tree/.git".to_owned(),
                client: Client {
                    name: "claude".to_owned(),
                    version: "1".to_owned(),
                },
                api: Api {
                    ws: 1,
                    hook: 1,
                    gate: gate_api,
                },
                version: "0.1.0".to_owned(),
                pid: 4242,
                gate_secret: gate_secret.to_owned(),
            };
            let body = serde_json::to_vec(&request).expect("a register body");
            self.control_call("/control/v1/register", body).await
        }

        pub(crate) async fn unregister(&self, server_id: &str) -> u16 {
            let body = json!({"server_id": server_id}).to_string().into_bytes();
            self.control_call("/control/v1/unregister", body).await
        }

        /// A live session of `server_id` with a cookie of `pairing` on it.
        pub(crate) async fn seat(&self, server_id: &str, pairing: &str) -> Seat {
            self.seat_with(server_id, pairing, Some(SESSION)).await
        }

        pub(crate) async fn seat_with(
            &self,
            server_id: &str,
            pairing: &str,
            session_id: Option<&str>,
        ) -> Seat {
            let key = secret(server_id);
            let up = Upstream::start(server_id, &key).await;
            let status = self
                .register(server_id, up.port(), &key, session_id, 1)
                .await;
            assert_eq!(status, 200, "the session registers");
            let cookie = self.cookies.mint(server_id, pairing);
            Seat {
                up,
                secret: key,
                cookie,
            }
        }

        /// Every audit line written so far.
        pub(crate) fn audit(&self) -> Vec<AuditLine> {
            let chain = lock(&self.fakes.audit);
            (1..=chain.len() as u64)
                .filter_map(|seq| chain.line(seq))
                .map(|line| proto::from_slice(line).expect("an audit line"))
                .collect()
        }

        /// The kit's own registry and pairings are never what the relay writes.
        pub(crate) fn untouched(&self) {
            assert_eq!(self.fakes.registry.server_ids().len(), 0);
            assert!(!self.fakes.pairings.paired());
        }

        /// The envelope of a recorded input POST, verified live against the
        /// pinned trust with every binding the session checks.
        pub(crate) fn verified(
            &self,
            call: &Recorded,
            server_id: &str,
        ) -> (InputRequest, InputBody) {
            let request: InputRequest = proto::from_slice(&call.body).expect("an input request");
            let trust = load_trust(&self.env.trust_path()).expect("trust");
            let pin = load_pin(&self.env.pin_path()).expect("pin");
            let body =
                check_input(&request, &trust, &pin, server_id).expect("a verifying envelope");
            (request, body)
        }

        /// A started pairing module over `ids`, closing sockets through the relay.
        pub(crate) fn pairing(&self, ids: &[&str]) -> Arc<Pairing> {
            seed_pairings(&self.env, ids);
            let platform = Platform {
                os: Os::Linux,
                display: true,
                wsl: false,
                ssh: false,
                macos_major: None,
            };
            Pairing::new(
                PairSettings {
                    state_dir: self.env.state_dir(),
                    run_dir: self.env.run_dir(),
                    platform,
                    opener: Arc::new(NoBrowser),
                    clock: Arc::new(FixedClock),
                    revoke: self.relay.clone(),
                },
                &self.state,
            )
            .expect("a pairing module")
        }
    }

    pub(crate) fn check_input(
        request: &InputRequest,
        trust: &Trust,
        pin: &Pin,
        server_id: &str,
    ) -> Result<InputBody, String> {
        let expect = Expect {
            payload_type: TYPE_INPUT,
            server_id: Some(server_id),
            epoch: Some(EPOCH),
            session_id: Some(SESSION),
            now: now_secs(),
            mode: Mode::Live,
        };
        let verified = verify(request.envelope.as_bytes(), trust, pin, &expect)
            .map_err(|error| error.slug().to_owned())?;
        let body: InputBody =
            proto::from_slice(verified.payload()).map_err(|error| error.to_string())?;
        let signed = (&body.action_id, &body.action_kind, &body.data_sha256);
        let sent = (
            &request.action.id,
            &request.action.kind,
            &sha256_hex(request.action.data.as_bytes()),
        );
        if signed == sent {
            Ok(body)
        } else {
            Err("binding_mismatch".to_owned())
        }
    }

    fn seed_pairings(env: &GateEnv, ids: &[&str]) {
        let rows: Vec<Value> = ids
            .iter()
            .map(|id| {
                let key = loop {
                    let mut seed = [0u8; 32];
                    getrandom::fill(&mut seed).expect("random bytes");
                    if let Ok(key) = SigningKey::from_slice(&seed) {
                        break key;
                    }
                };
                let point = key.verifying_key().to_sec1_point(false);
                let bytes = point.as_bytes();
                json!({
                    "id": id,
                    "origin": "http://hex-gate.localhost:7741",
                    "created": "2026-12-01T00:00:00Z",
                    "last_seen": "2026-12-01T00:00:00Z",
                    "cookie_sha256": sha256_hex(id.as_bytes()),
                    "device_jwk": {
                        "kty": "EC",
                        "crv": "P-256",
                        "x": B64.encode(&bytes[1..33]),
                        "y": B64.encode(&bytes[33..65]),
                    },
                    "ua": "test",
                })
            })
            .collect();
        let table = json!({"schema_version": 1, "pairings": rows});
        hex::paths::write_private(
            &env.state_dir().join("pairings.json"),
            table.to_string().as_bytes(),
        )
        .expect("a pairings file");
    }

    /// The audit trail of two input frames: `relay` before each POST, `delivered`
    /// after it, and the entry carries what the envelope signs.
    pub(crate) fn check_trail(
        rig: &Rig,
        at_post: &[(usize, Value)],
        request: &InputRequest,
        body: &InputBody,
    ) {
        let seen: Vec<(usize, &str)> = at_post
            .iter()
            .map(|(len, line)| (*len, line["event"].as_str().unwrap_or_default()))
            .collect();
        assert_eq!(seen, [(1, "relay"), (3, "relay")]);
        let lines = rig.audit();
        let events: Vec<&str> = lines
            .iter()
            .map(|line| match line.event {
                AuditEvent::Relay(_) => "relay",
                AuditEvent::Delivered(_) => "delivered",
                _ => "other",
            })
            .collect();
        assert_eq!(events, ["relay", "delivered", "relay", "delivered"]);
        let entry = relay_entry(&lines[0]);
        assert_eq!(entry.outcome, SignedOutcome::Signed);
        assert_eq!(
            (
                entry.server_id.as_str(),
                entry.session_id.as_str(),
                entry.pairing.as_str()
            ),
            ("srv-a", SESSION, "p1")
        );
        assert_eq!(
            (entry.action_id.as_str(), entry.action_kind.as_str()),
            ("c1", "press")
        );
        assert_eq!(entry.data_sha256, body.data_sha256);
        assert_eq!(entry.nonce, body.nonce);
        assert_eq!(
            entry.envelope_sha256,
            sha256_hex(request.envelope.as_bytes())
        );
        let AuditEvent::Delivered(done) = &lines[1].event else {
            panic!("not delivered")
        };
        assert_eq!(
            (
                done.reference.as_str(),
                done.server_id.as_str(),
                done.outcome
            ),
            ("c1", "srv-a", Delivery::Applied)
        );
    }

    fn relay_entry(line: &AuditLine) -> &RelayEntry {
        match &line.event {
            AuditEvent::Relay(entry) => entry,
            other => panic!("not a relay entry: {other:?}"),
        }
    }

    /// A session with its stand-in and the browser's cookie on it.
    pub(crate) struct Seat {
        pub(crate) up: Upstream,
        pub(crate) secret: String,
        pub(crate) cookie: String,
    }

    // -----------------------------------------------------------------
    // The receipt a session keeps
    // -----------------------------------------------------------------

    /// What `POST /gate/v1/input` does: verify, bind, refuse a nonce seen
    /// before, apply an action id once.
    pub(crate) struct Receipt {
        trust: Trust,
        pin: Pin,
        server_id: String,
        seen: Mutex<HashSet<String>>,
        effects: Mutex<Vec<String>>,
    }

    impl Receipt {
        pub(crate) fn new(env: &GateEnv, server_id: &str) -> Self {
            Self {
                trust: load_trust(&env.trust_path()).expect("trust"),
                pin: load_pin(&env.pin_path()).expect("pin"),
                server_id: server_id.to_owned(),
                seen: Mutex::new(HashSet::new()),
                effects: Mutex::new(Vec::new()),
            }
        }

        pub(crate) fn effects(&self) -> Vec<String> {
            lock(&self.effects).clone()
        }

        pub(crate) fn answer(&self, call: &Recorded) -> Page {
            let refuse = |slug: &str| refusal_page(call, 403, "policy", slug);
            let Ok(request) = proto::from_slice::<InputRequest>(&call.body) else {
                return refuse("malformed");
            };
            let body = match check_input(&request, &self.trust, &self.pin, &self.server_id) {
                Ok(body) => body,
                Err(slug) => return refuse(&slug),
            };
            if !lock(&self.seen).insert(body.nonce) {
                return refuse("replay");
            }
            let mut effects = lock(&self.effects);
            if !effects.contains(&request.action.id) {
                effects.push(request.action.id);
            }
            ack_page(call)
        }
    }

    // -----------------------------------------------------------------
    // The browser's socket
    // -----------------------------------------------------------------

    #[derive(Debug)]
    pub(crate) struct Browser {
        socket: ClientSocket<TcpStream>,
        response: tungstenite::http::HeaderMap,
    }

    impl Browser {
        fn prepare(
            port: u16,
            server_id: &str,
            cookie: Option<&str>,
            pinned: bool,
        ) -> (tungstenite::http::Request<()>, TcpStream) {
            let host = format!("s-{server_id}.hex-gate.localhost:{port}");
            // An explicit receive buffer switches off receive-window
            // auto-tuning: a browser that never reads then holds the relay's
            // write blocked for good instead of letting it creep on and
            // restart the send deadline. Always on Windows; elsewhere for the
            // tests that time the relay's stall (`open_pinned`), as macOS
            // creeps too.
            let socket = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None)
                .expect("a socket");
            if pinned || cfg!(windows) {
                socket
                    .set_recv_buffer_size(64 * 1024)
                    .expect("a receive buffer");
            }
            socket
                .connect(&std::net::SocketAddrV4::new(Ipv4Addr::LOCALHOST, port).into())
                .expect("connects");
            let stream = TcpStream::from(socket);
            stream.set_read_timeout(Some(GUARD)).expect("a timeout");
            let mut request = format!("ws://{host}/ws/v1")
                .into_client_request()
                .expect("a request");
            let headers = request.headers_mut();
            let mut put = |name: &'static str, value: String| {
                headers.insert(name, value.parse().expect("a header value"));
            };
            put("Origin", format!("http://{host}"));
            put("Sec-Fetch-Site", "same-origin".to_owned());
            put("Sec-WebSocket-Protocol", "hex.console.v1".to_owned());
            put("Sec-WebSocket-Extensions", "permessage-deflate".to_owned());
            if let Some(value) = cookie {
                put("Cookie", format!("hex_gs={value}"));
            }
            (request, stream)
        }

        /// Upgrades `/ws/v1` on the session host; `Err` is the refusing status
        /// (0 when the failure is not an HTTP refusal).
        pub(crate) fn open(port: u16, server_id: &str, cookie: Option<&str>) -> Result<Self, u16> {
            Self::connect(port, server_id, cookie, false)
        }

        /// `open` with the receive buffer pinned on every platform, for a
        /// test that times how long the relay's write stays blocked.
        pub(crate) fn open_pinned(
            port: u16,
            server_id: &str,
            cookie: Option<&str>,
        ) -> Result<Self, u16> {
            Self::connect(port, server_id, cookie, true)
        }

        fn connect(
            port: u16,
            server_id: &str,
            cookie: Option<&str>,
            pinned: bool,
        ) -> Result<Self, u16> {
            let (request, stream) = Self::prepare(port, server_id, cookie, pinned);
            match client(request, stream) {
                Ok((socket, response)) => Ok(Self {
                    socket,
                    response: response.headers().clone(),
                }),
                Err(HandshakeError::Failure(WsError::Http(response))) => {
                    Err(response.status().as_u16())
                }
                Err(error) => {
                    eprintln!("the upgrade failed: {error}");
                    Err(0)
                }
            }
        }

        pub(crate) fn header(&self, name: &str) -> Option<&str> {
            self.response
                .get(name)
                .and_then(|value| value.to_str().ok())
        }

        pub(crate) fn send_text(&mut self, text: &str) {
            self.socket.send(ClientMessage::text(text)).expect("a send");
        }

        /// Sends a text frame; false when the socket no longer takes it.
        pub(crate) fn try_send_text(&mut self, text: &str) -> bool {
            self.socket.send(ClientMessage::text(text)).is_ok()
        }

        pub(crate) fn send_binary(&mut self, bytes: &[u8]) {
            self.socket
                .send(ClientMessage::binary(bytes.to_vec()))
                .expect("a send");
        }

        pub(crate) fn read_text(&mut self) -> String {
            loop {
                match self.socket.read() {
                    Ok(ClientMessage::Text(text)) => return text.as_str().to_owned(),
                    Ok(ClientMessage::Ping(_) | ClientMessage::Pong(_)) => {}
                    other => panic!("no text frame: {other:?}"),
                }
            }
        }

        /// The code the socket closes with; `None` when it ends with no close frame.
        pub(crate) fn read_close(&mut self) -> Option<u16> {
            loop {
                match self.socket.read() {
                    Ok(ClientMessage::Close(frame)) => return frame.map(|f| u16::from(f.code)),
                    Ok(_) => {}
                    Err(_) => return None,
                }
            }
        }
    }
}

use support::{
    Browser, EPOCH, Page, Receipt, Req, Rig, SESSION, SILENCE, ack_page, assert_none, check_trail,
    data_of, error_page, refusal_page, secret,
};

fn input_frame(id: &str, kind: &str, data: &str) -> String {
    format!(r#"{{"schema_version":1,"id":"{id}","type":"{kind}","data":{data}}}"#)
}

fn assert_error(reply: &support::Reply, status: u16, class: &str, what: &str) {
    assert_eq!(reply.status, status, "{what}");
    assert_eq!(reply.class(), class, "{what}");
}

// ---------------------------------------------------------------------
// Paths and the allowlist
// ---------------------------------------------------------------------

/// Every refusal of the path rules is a 404 and the session sees nothing.
#[tokio::test]
async fn every_path_case_is_404_and_never_reaches_the_session() {
    let rig = Rig::new().await;
    let key = secret("a");
    let fake = FakeSession::start(SessionSpec::new("srv-a", EPOCH, &key)).expect("a session");
    rig.register("srv-a", fake.port(), &key, Some(SESSION), 1)
        .await;
    let cookie = rig.cookies.mint("srv-a", "p1");
    let before = fake.requests().len();
    let cases = [
        "/r/a%2Fb",
        "/r/a%2fb",
        "/r/a%5Cb",
        "/r/a%5cb",
        "/r/a%00b",
        "/r/%00",
        "/r/../etc",
        "/r/a/../b",
        "/r/a/..",
        "/r/%2e%2e/x",
        "/r/%2E%2E/x",
        "/r/.%2e/x",
        "/r/a%3Ab",
        "/r/a:b",
        "/r/f.md::$DATA",
        "/r/PROGRA~1/x",
        "/r/a~9",
        "/r//x",
        "/r/a//b",
        "/f/a%2Fb",
        "/f/../x",
        "/f//x",
        "/t/a%5Cb",
        "/t/x:y",
        "/inbox/..",
        "/inbox/a%2fb",
        "/assets/../x",
        "/assets/a%2fb",
        "/assets//x",
        "/activity/%00",
    ];
    for path in cases {
        let reply = rig.fetch("srv-a", path, &cookie).await;
        assert_error(&reply, 404, "not_found", path);
    }
    assert_eq!(fake.requests().len(), before, "the session saw a request");
}

#[tokio::test]
async fn a_path_off_the_allowlist_is_404_and_never_reaches_the_session() {
    let rig = Rig::new().await;
    let key = secret("a");
    let fake = FakeSession::start(SessionSpec::new("srv-a", EPOCH, &key)).expect("a session");
    rig.register("srv-a", fake.port(), &key, Some(SESSION), 1)
        .await;
    let cookie = rig.cookies.mint("srv-a", "p1");
    let before = fake.requests().len();
    let misses = [
        "/gate/v1/summary",
        "/gate/v1/consent",
        "/gate/v1/input",
        "/hook/v1/ingest",
        "/auth",
        "/auth/login",
        "/api/v1/sessions",
        "/pair",
        "/_gate/probe",
        "/rr/x",
        "/inboxy",
        "/activityx",
        "/ws",
        "/ws/v1/extra",
        "/R/x",
        "/assetsx/a.js",
    ];
    for path in misses {
        let reply = rig.fetch("srv-a", path, &cookie).await;
        assert_error(&reply, 404, "not_found", path);
    }
    assert_eq!(fake.requests().len(), before, "the session saw a request");
}

#[tokio::test]
async fn an_allowlisted_path_maps_one_to_one_onto_the_session_with_its_query() {
    let rig = Rig::new().await;
    let key = secret("a");
    let fake = FakeSession::start(SessionSpec::new("srv-a", EPOCH, &key)).expect("a session");
    rig.register("srv-a", fake.port(), &key, Some(SESSION), 1)
        .await;
    let cookie = rig.cookies.mint("srv-a", "p1");
    let mut cases = vec![
        ("/", ""),
        ("/r/docs/a%20b.md?rev=1&x=y", "rev=1&x=y"),
        ("/t/thread-1", ""),
        ("/inbox", ""),
        ("/inbox/42", ""),
        ("/activity", ""),
        ("/f/img.png", ""),
        ("/assets/app.js", ""),
    ];
    if cfg!(debug_assertions) {
        cases.push(("/gallery", ""));
    }
    for (path, query) in cases {
        let plain = path.split('?').next().unwrap_or(path);
        let target = format!("/gate/v1/c{plain}");
        fake.script("GET", &target, Reply::json(200, &json!({"ok": true})));
        let reply = rig.fetch("srv-a", path, &cookie).await;
        assert_eq!(reply.status, 200, "{path}");
        let calls = fake.calls_to(&target);
        assert_eq!(calls.len(), 1, "{path}");
        assert_eq!(calls[0].query, query, "{path}");
        assert_eq!(calls[0].bearer(), Some(key.as_str()), "{path}");
    }
    if !cfg!(debug_assertions) {
        let reply = rig.fetch("srv-a", "/gallery", &cookie).await;
        assert_error(&reply, 404, "not_found", "/gallery in a release build");
    }
}

/// Only a read reaches the session, and no POST reaches `/gate/v1/input`.
#[tokio::test]
async fn only_a_read_is_relayed() {
    let rig = Rig::new().await;
    let seat = rig.seat("srv-a", "p1").await;
    let before = seat.up.requests().len();
    for method in ["POST", "PUT", "DELETE", "PATCH"] {
        for path in ["/r/x.md", "/gate/v1/input", "/inbox"] {
            let reply = rig
                .send(Req::get("srv-a", path).method(method).cookie(&seat.cookie))
                .await;
            assert!([404, 405].contains(&reply.status), "{method} {path}");
        }
    }
    assert_eq!(seat.up.requests().len(), before);
}

// ---------------------------------------------------------------------
// Credential
// ---------------------------------------------------------------------

#[tokio::test]
async fn a_request_without_a_live_hex_gs_is_401_and_never_reaches_the_session() {
    let rig = Rig::new().await;
    let a = rig.seat("srv-a", "p1").await;
    let b = rig.seat("srv-b", "p1").await;
    let before = (a.up.requests().len(), b.up.requests().len());
    let none = rig.send(Req::get("srv-a", "/r/x.md")).await;
    assert_error(&none, 401, "unauthorized", "no cookie");
    let wrong = rig.fetch("srv-a", "/r/x.md", &secret("not minted")).await;
    assert_error(&wrong, 401, "unauthorized", "an unknown value");
    let other = rig.fetch("srv-b", "/r/x.md", &a.cookie).await;
    assert_error(&other, 401, "unauthorized", "another session's cookie");
    assert_eq!((a.up.requests().len(), b.up.requests().len()), before);
}

/// An expired `hex_gs` on a page navigation answers a page that returns to
/// the overview on the gate origin.
#[tokio::test]
async fn an_expired_hex_gs_answers_a_page_back_to_the_overview() {
    let rig = Rig::new().await;
    let seat = rig.seat("srv-a", "p1").await;
    rig.cookies.revoke(&seat.cookie);
    let reply = rig
        .send(
            Req::get("srv-a", "/r/x.md")
                .cookie(&seat.cookie)
                .h("accept", "text/html"),
        )
        .await;
    assert_eq!(reply.status, 401);
    assert!(
        reply
            .header("content-type")
            .is_some_and(|value| value.starts_with("text/html"))
    );
    let page = String::from_utf8_lossy(&reply.body).into_owned();
    let overview = format!("http://hex-gate.localhost:{}/", rig.port);
    assert!(page.contains(&overview), "{page}");
    assert_none(
        &seat.up.calls("GET", "/gate/v1/c/r/x.md"),
        "nothing expected",
    );
}

// ---------------------------------------------------------------------
// Header filters
// ---------------------------------------------------------------------

#[tokio::test]
async fn only_four_request_headers_pass_and_the_daemon_adds_its_own() {
    let rig = Rig::new().await;
    let key = secret("a");
    let fake = FakeSession::start(SessionSpec::new("srv-a", EPOCH, &key)).expect("a session");
    rig.register("srv-a", fake.port(), &key, Some(SESSION), 1)
        .await;
    let cookie = rig.cookies.mint("srv-a", "p1");
    fake.script("GET", "/gate/v1/c/r/h.md", Reply::json(200, &json!({})));
    let passing = [
        ("accept", "text/html"),
        ("accept-language", "de"),
        ("if-none-match", "\"v1\""),
        ("if-modified-since", "Sat, 01 Jan 2000 00:00:00 GMT"),
    ];
    let mut req = Req::get("srv-a", "/r/h.md").cookie(&cookie);
    for (name, value) in passing {
        req = req.h(name, value);
    }
    let dropped = [
        ("authorization", "Bearer from-the-browser"),
        ("origin", "http://evil.example"),
        ("referer", "http://evil.example/"),
        ("x-forwarded-for", "10.0.0.1"),
        ("user-agent", "test"),
        ("range", "bytes=0-1"),
        ("accept-encoding", "gzip"),
        ("sec-fetch-site", "same-origin"),
        ("x-custom", "1"),
    ];
    for (name, value) in dropped {
        req = req.h(name, value);
    }
    assert_eq!(rig.send(req).await.status, 200);
    let calls = fake.calls_to("/gate/v1/c/r/h.md");
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    for (name, value) in passing {
        assert_eq!(call.header(name), Some(value), "{name}");
    }
    let allowed = [
        "host",
        "authorization",
        "accept",
        "accept-language",
        "if-none-match",
        "if-modified-since",
    ];
    for (name, _) in &call.headers {
        assert!(
            allowed.contains(&name.as_str()),
            "{name} reached the session"
        );
    }
    assert_eq!(
        call.header("host"),
        Some(format!("127.0.0.1:{}", fake.port()).as_str())
    );
    assert_eq!(call.bearer(), Some(key.as_str()));
    let credentials = call.headers.iter().filter(|(n, _)| n == "authorization");
    assert_eq!(credentials.count(), 1);
    assert!(
        !call
            .headers
            .iter()
            .any(|(_, value)| value.contains(&cookie))
    );
}

#[tokio::test]
async fn response_headers_are_filtered_and_the_shell_adds_its_own() {
    let rig = Rig::new().await;
    let seat = rig.seat("srv-a", "p1").await;
    seat.up.script(|_| {
        Page::new(200, "text/html; charset=utf-8", b"<html>ok</html>")
            .with("ETag", "\"v1\"")
            .with("Last-Modified", "Sat, 01 Jan 2000 00:00:00 GMT")
            .with("Vary", "Accept")
            .with("Set-Cookie", "a=1; Path=/")
            .with("Set-Cookie", "b=2; Domain=hex-gate.localhost")
            .with("Refresh", "0; url=http://evil.example/")
            .with("Link", "<http://evil.example/>; rel=preload")
            .with("Access-Control-Allow-Origin", "*")
            .with("Access-Control-Allow-Credentials", "true")
            .with("Clear-Site-Data", "\"cookies\"")
            .with("Service-Worker-Allowed", "/")
            .with("Strict-Transport-Security", "max-age=63072000")
            .with("Content-Security-Policy", "default-src *")
            .with("X-Frame-Options", "SAMEORIGIN")
            .with("Cross-Origin-Resource-Policy", "cross-origin")
            .with("Cache-Control", "public, max-age=999")
            .with("Permissions-Policy", "camera=*")
            .with("X-Custom", "1")
            .with("Server", "evil")
    });
    let reply = rig.fetch("srv-a", "/r/page.md", &seat.cookie).await;
    assert_eq!(reply.status, 200);
    assert_eq!(
        reply.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(reply.header("etag"), Some("\"v1\""));
    assert_eq!(
        reply.header("last-modified"),
        Some("Sat, 01 Jan 2000 00:00:00 GMT")
    );
    assert_eq!(reply.header("vary"), Some("Accept"));
    for name in [
        "set-cookie",
        "refresh",
        "link",
        "access-control-allow-origin",
        "access-control-allow-credentials",
        "clear-site-data",
        "service-worker-allowed",
        "strict-transport-security",
        "permissions-policy",
        "x-custom",
        "server",
    ] {
        assert!(reply.headers.get(name).is_none(), "{name} passed");
    }
    assert_eq!(reply.header("x-frame-options"), Some("DENY"));
    assert_eq!(
        reply.header("cross-origin-resource-policy"),
        Some("same-origin")
    );
    assert_eq!(reply.header("cache-control"), Some("no-store"));
    assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(reply.header("referrer-policy"), Some("no-referrer"));
    let csp = reply.header("content-security-policy").unwrap_or_default();
    assert!(csp.contains("default-src 'none'"), "{csp}");
}

#[tokio::test]
async fn encoding_and_length_pass_and_a_sandbox_policy_passes_on_non_html() {
    let rig = Rig::new().await;
    let seat = rig.seat("srv-a", "p1").await;
    seat.up.script(|call| match call.path.as_str() {
        "/gate/v1/c/r/z.css" => {
            Page::new(200, "text/css", b"abcde").with("Content-Encoding", "gzip")
        }
        "/gate/v1/c/r/pic.svg" => {
            Page::new(200, "image/svg+xml", b"<svg/>").with("Content-Security-Policy", "sandbox")
        }
        _ => Page::json(200, &json!({})).with("Content-Security-Policy", "default-src *"),
    });
    let css = rig.fetch("srv-a", "/r/z.css", &seat.cookie).await;
    assert_eq!(css.header("content-encoding"), Some("gzip"));
    assert_eq!(css.header("content-length"), Some("5"));
    assert_eq!(css.body, b"abcde");
    let svg = rig.fetch("srv-a", "/r/pic.svg", &seat.cookie).await;
    assert_eq!(svg.header("content-security-policy"), Some("sandbox"));
    let other = rig.fetch("srv-a", "/r/data.json", &seat.cookie).await;
    assert!(other.headers.get("content-security-policy").is_none());
}

#[tokio::test]
async fn a_location_passes_as_a_path_and_any_other_is_502() {
    let rig = Rig::new().await;
    let seat = rig.seat("srv-a", "p1").await;
    let port = seat.up.port();
    let go = |location: String| {
        seat.up
            .script(move |_| Page::json(302, &json!({})).with("Location", &location));
    };
    for (given, passed) in [
        ("/r/other.md?x=1".to_owned(), "/r/other.md?x=1"),
        (format!("http://127.0.0.1:{port}/r/x?y=1"), "/r/x?y=1"),
    ] {
        go(given.clone());
        let reply = rig.fetch("srv-a", "/r/go.md", &seat.cookie).await;
        assert_eq!(reply.status, 302, "{given}");
        assert_eq!(reply.header("location"), Some(passed), "{given}");
    }
    for refused in [
        "http://evil.example/x".to_owned(),
        "//evil.example/x".to_owned(),
        format!("http://127.0.0.1:{}/x", port.wrapping_add(1)),
        format!("https://127.0.0.1:{port}/x"),
        format!("http://localhost:{port}/x"),
        format!("http://[::1]:{port}/x"),
        "javascript:alert(1)".to_owned(),
    ] {
        go(refused.clone());
        let reply = rig.fetch("srv-a", "/r/go.md", &seat.cookie).await;
        assert_eq!(reply.status, 502, "{refused}");
        assert!(reply.headers.get("location").is_none(), "{refused}");
        assert!(!reply.class().is_empty(), "{refused}");
    }
}

#[tokio::test]
async fn a_content_type_off_the_list_is_502() {
    let rig = Rig::new().await;
    let seat = rig.seat("srv-a", "p1").await;
    let serve = |content_type: Option<&'static str>| {
        seat.up.script(move |_| match content_type {
            Some(value) => Page::new(200, value, b"x"),
            None => Page::bare(200, b"x"),
        });
    };
    for allowed in [
        "text/html",
        "text/html; charset=utf-8",
        "TEXT/CSS",
        "text/css",
        "text/javascript",
        "application/json",
        "image/png",
        "image/jpeg",
        "image/gif",
        "image/webp",
        "image/svg+xml",
        "font/woff2",
    ] {
        serve(Some(allowed));
        let reply = rig.fetch("srv-a", "/r/t", &seat.cookie).await;
        assert_eq!(reply.status, 200, "{allowed}");
        assert_eq!(reply.header("content-type"), Some(allowed), "{allowed}");
    }
    for refused in [
        Some("application/octet-stream"),
        Some("text/plain"),
        Some("application/javascript"),
        Some("application/pdf"),
        Some("application/xhtml+xml"),
        Some("text/xml"),
        Some("image/x-icon"),
        Some("font/woff"),
        Some("application/wasm"),
        Some("multipart/mixed"),
        Some("text/htmlx"),
        None,
    ] {
        serve(refused);
        let reply = rig.fetch("srv-a", "/r/t", &seat.cookie).await;
        assert_eq!(reply.status, 502, "{refused:?}");
    }
}

// ---------------------------------------------------------------------
// Failure classes
// ---------------------------------------------------------------------

#[tokio::test]
async fn an_unknown_session_is_404_not_found() {
    let rig = Rig::new().await;
    let cookie = rig.cookies.mint("ghost", "p1");
    let reply = rig.fetch("ghost", "/r/x.md", &cookie).await;
    assert_error(&reply, 404, "not_found", "unknown sid");
    rig.untouched();
}

/// A browser sends the host label lower-cased; the table holds the
/// upper-case ULID the session registered.
#[tokio::test]
async fn a_lower_case_host_label_reaches_the_session_registered_as_the_upper_case_id() {
    const ID: &str = "01J9Z8MQ3N5P7R2T4V6X8Y0ABC";
    let rig = Rig::new().await;
    let key = secret("a");
    let fake = FakeSession::start(SessionSpec::new(ID, EPOCH, &key)).expect("a session");
    assert_eq!(
        rig.register(ID, fake.port(), &key, Some(SESSION), 1).await,
        200
    );
    let cookie = rig.cookies.mint(ID, "p1");
    let target = "/gate/v1/c/r/x.md";
    fake.script("GET", target, Reply::json(200, &json!({"ok": true})));
    let reply = rig
        .fetch(&ID.to_ascii_lowercase(), "/r/x.md", &cookie)
        .await;
    assert_eq!(reply.status, 200, "lower-case label");
    assert_eq!(fake.calls_to(target).len(), 1);
    let mixed: String = ID
        .chars()
        .enumerate()
        .map(|(at, c)| if at < 13 { c } else { c.to_ascii_lowercase() })
        .collect();
    let reply = rig.fetch(&mixed, "/r/x.md", &cookie).await;
    assert_eq!(reply.status, 200, "mixed-case label");
}

/// A label that is no ULID in any case names no session, even one whose
/// upper-cased form is in the table.
#[tokio::test]
async fn a_label_that_is_no_ulid_is_404_and_never_reaches_the_session() {
    let rig = Rig::new().await;
    let key = secret("a");
    let fake = FakeSession::start(SessionSpec::new("SRV-A", EPOCH, &key)).expect("a session");
    rig.register("SRV-A", fake.port(), &key, Some(SESSION), 1)
        .await;
    let cookie = rig.cookies.mint("srv-a", "p1");
    let reply = rig.fetch("srv-a", "/r/x.md", &cookie).await;
    assert_error(&reply, 404, "not_found", "label that is no ULID");
    assert_none(&fake.calls_to("/gate/v1/c/r/x.md"), "nothing expected");
}

#[tokio::test]
async fn a_session_out_of_the_api_range_is_409_conflict() {
    let rig = Rig::new().await;
    let key = secret("a");
    let up = support::Upstream::start("srv-a", &key).await;
    assert_eq!(
        rig.register("srv-a", up.port(), &key, Some(SESSION), 2)
            .await,
        200
    );
    let cookie = rig.cookies.mint("srv-a", "p1");
    let reply = rig.fetch("srv-a", "/r/x.md", &cookie).await;
    assert_error(&reply, 409, "conflict", "incompatible");
    assert_none(&up.calls("GET", "/gate/v1/c/r/x.md"), "nothing expected");
}

#[tokio::test]
async fn a_refused_connection_is_502_unavailable_with_a_retry_after_of_5() {
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    seat.up.kill().await;
    let reply = rig.fetch("srv-a", "/r/x.md", &seat.cookie).await;
    assert_error(&reply, 502, "unavailable", "refused");
    assert_eq!(reply.retry_after(), Some(5));
}

/// A listener that fails the identity challenge is never sent the secret.
#[tokio::test]
async fn a_failed_identity_is_502_unavailable_and_the_secret_stays_home() {
    let rig = Rig::new().await;
    let seat = rig.seat("srv-a", "p1").await;
    seat.up.lie();
    let reply = rig.fetch("srv-a", "/r/x.md", &seat.cookie).await;
    assert_error(&reply, 502, "unavailable", "failed identity");
    assert_eq!(reply.retry_after(), Some(5));
    let credentialed = seat
        .up
        .requests()
        .iter()
        .any(|call| call.header("authorization").is_some());
    assert!(!credentialed, "the secret was sent");
}

#[tokio::test]
async fn no_answer_within_the_deadline_is_504_timeout() {
    let rig = Rig::start(Settings { timeout: SILENCE }).await;
    let seat = rig.seat("srv-a", "p1").await;
    seat.up.script(|_| Page::hang());
    let reply = rig.fetch("srv-a", "/r/x.md", &seat.cookie).await;
    assert_error(&reply, 504, "timeout", "no answer");
}

#[test]
fn the_response_deadline_is_ten_seconds() {
    assert_eq!(Settings::default().timeout, Duration::from_secs(10));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_draining_daemon_closes_sockets_4102_and_answers_503() {
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    let mut browser = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    let _socket = seat.up.accept().await;
    rig.relay.drain();
    assert_eq!(browser.read_close(), Some(4102));
    let reply = rig.fetch("srv-a", "/r/x.md", &seat.cookie).await;
    assert_error(&reply, 503, "unavailable", "draining");
    assert_eq!(reply.retry_after(), Some(2));
    assert_eq!(
        Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect_err("refused"),
        503
    );
}

// ---------------------------------------------------------------------
// The socket
// ---------------------------------------------------------------------

/// When the session's sends stopped advancing: the relay's send deadline runs
/// from the stall, and how much a kernel buffers before one differs by platform
/// (Windows auto-tunes loopback buffers far larger than Linux), so the tests
/// time from here and not from the first push.
async fn stalled_since(up: &support::UpSocket) -> std::time::Instant {
    let (mut seen, mut changed) = (up.delivered(), std::time::Instant::now());
    while changed.elapsed() < Duration::from_secs(1) {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let now = up.delivered();
        if now != seen {
            (seen, changed) = (now, std::time::Instant::now());
        }
    }
    changed
}

/// A browser that never reads must not make the relay hold what the session
/// pushes: the session's sends stall after the kernel buffers fill, far short
/// of all it has to send, and the relay lets both sockets go once its send
/// deadline passes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_browser_that_never_reads_stalls_the_session_and_is_dropped_at_the_send_deadline() {
    const FRAME: usize = 256 * 1024;
    const PUSHED: u64 = 400;
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    let mut browser = Browser::open_pinned(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    let mut up = seat.up.accept().await;
    let frame = "x".repeat(FRAME);
    for _ in 0..PUSHED {
        up.send(&frame);
    }
    let stalled = stalled_since(&up).await;
    let ended = up.ended(Duration::from_secs(40)).await;
    let took = stalled.elapsed();
    let delivered = up.delivered();
    assert!(ended, "the relay still holds the session socket");
    // The send deadline plus the closing frame's 2 s; the rest is scheduling.
    assert!(
        took < Duration::from_millis(12_500),
        "the relay let go after {took:?}"
    );
    // The relay holds one frame; the rest waits in the session's own socket.
    assert!(
        delivered * 4 < PUSHED,
        "{delivered} of {PUSHED} frames left the session"
    );
    // The pipe to the browser is full, so no closing frame can reach it: the
    // browser reads what was buffered and then the end of the stream.
    assert_eq!(browser.read_close(), None);
}

/// A browser that stops reading past the send deadline but drains inside the
/// closing frame's own deadline is told why: close 4008, the slow consumer.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_browser_that_drains_within_the_closing_deadline_is_told_4008() {
    const FRAME: usize = 256 * 1024;
    const PUSHED: u64 = 400;
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    let mut browser = Browser::open_pinned(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    let up = seat.up.accept().await;
    let frame = "x".repeat(FRAME);
    for _ in 0..PUSHED {
        up.send(&frame);
    }
    // The send deadline is 10 s from the stall and the closing frame gets 2 s
    // more: reading from 10.6 s on lands inside that second window. The relay
    // shows nothing to wait on before its deadline, so the wait is a fixed one.
    let stalled = stalled_since(&up).await;
    tokio::time::sleep(Duration::from_millis(10_600).saturating_sub(stalled.elapsed())).await;
    let read = tokio::task::spawn_blocking(move || browser.read_close());
    assert_eq!(read.await.expect("the reader ran"), Some(4008));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn server_and_read_frames_pass_verbatim_on_the_subprotocol_alone() {
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    let mut browser = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    assert_eq!(
        browser.header("sec-websocket-protocol"),
        Some("hex.console.v1")
    );
    assert_eq!(browser.header("sec-websocket-extensions"), None);
    let mut up = seat.up.accept().await;
    let call = &up.request;
    let port = seat.up.port();
    assert_eq!(call.bearer(), Some(seat.secret.as_str()));
    assert_eq!(
        call.header("host"),
        Some(format!("127.0.0.1:{port}").as_str())
    );
    assert_eq!(
        call.header("origin"),
        Some(format!("http://127.0.0.1:{port}").as_str())
    );
    assert_eq!(
        call.header("sec-websocket-protocol"),
        Some("hex.console.v1")
    );
    for name in ["cookie", "sec-websocket-extensions", "sec-fetch-site"] {
        assert!(call.header(name).is_none(), "{name} reached the session");
    }

    let welcome = r#"{"schema_version":1,"seq":1,  "type":"welcome","data":{"x":[1, 2]}}"#;
    up.send(welcome);
    assert_eq!(browser.read_text(), welcome);
    let reads = [
        r#"{"schema_version":1,"id":"h1","type":"hello","data":{ "subscriptions":[], "pending_actions":[] }}"#,
        r#"{"schema_version":1,"id":"s1","type":"subscribe","data":{"topic":"inbox"}}"#,
        r#"{"schema_version":1,"id":"u1","type":"unsubscribe","data":{"topic":"inbox"}}"#,
    ];
    for frame in reads {
        browser.send_text(frame);
        assert_eq!(up.text().await, frame);
    }
    assert_none(&seat.up.calls("POST", "/gate/v1/input"), "nothing expected");
    assert_none(&rig.audit(), "a read frame is not an act");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_binary_client_frame_closes_1003() {
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    let mut browser = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    let mut up = seat.up.accept().await;
    browser.send_binary(&[1, 2, 3]);
    assert_eq!(browser.read_close(), Some(1003));
    up.nothing().await;
}

/// A text frame that is no read frame and no valid input frame (a repeated
/// key, an unknown type) never reaches the session: it is neither signed nor
/// logged nor counted by the bucket, so the socket closes with policy.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_frame_that_is_neither_read_nor_input_closes_1008_and_the_session_sees_nothing() {
    let frames = [
        r#"{"id":"d1","type":"press","type":"hello","data":{}}"#,
        r#"{"schema_version":1,"type":"bogus"}"#,
        r#"{"id":"x1","type":"hello","id":"x2"}"#,
        "not json",
    ];
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    for frame in frames {
        let mut browser = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
        let mut up = seat.up.accept().await;
        browser.send_text(frame);
        assert_eq!(browser.read_close(), Some(1008), "{frame}");
        up.nothing().await;
    }
    assert_none(&seat.up.calls("POST", "/gate/v1/input"), "nothing signed");
    assert_none(&rig.audit(), "nothing logged");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_sessions_own_close_codes_pass_through() {
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    for code in [1000, 1001, 4000, 4001, 4050, 4099] {
        let mut browser = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
        let up = seat.up.accept().await;
        up.close(code);
        assert_eq!(browser.read_close(), Some(code), "{code}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_upgrade_without_a_live_hex_gs_is_401_and_the_session_sees_none() {
    let rig = Rig::new().await;
    let seat = rig.seat("srv-a", "p1").await;
    let other = rig.seat("srv-b", "p1").await;
    let wrong = secret("not minted");
    for cookie in [None, Some(wrong.as_str()), Some(other.cookie.as_str())] {
        assert_eq!(
            Browser::open(rig.port, "srv-a", cookie).expect_err("refused"),
            401
        );
    }
    let upgrades = seat
        .up
        .requests()
        .iter()
        .filter(|call| call.path.ends_with("/ws/v1"))
        .count();
    assert_eq!(upgrades, 0);
}

// ---------------------------------------------------------------------
// Close codes of the daemon
// ---------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_that_exits_cleanly_closes_sockets_4101_and_the_next_get_is_404() {
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    let mut browser = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    let up = seat.up.accept().await;
    assert_eq!(rig.unregister("srv-a").await, 200);
    up.close(1001);
    assert_eq!(browser.read_close(), Some(4101));
    let reply = rig.fetch("srv-a", "/r/x.md", &seat.cookie).await;
    assert_error(&reply, 404, "not_found", "after unregister");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_killed_session_closes_sockets_4101_then_502_then_404_after_150_s() {
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    let mut browser = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    let _socket = seat.up.accept().await;
    seat.up.kill().await;
    assert_eq!(browser.read_close(), Some(4101));
    let at_once = rig.fetch("srv-a", "/r/x.md", &seat.cookie).await;
    assert_error(&at_once, 502, "unavailable", "killed");
    rig.clock.advance(REGISTRATION_TTL);
    let later = rig.fetch("srv-a", "/r/x.md", &seat.cookie).await;
    assert_error(&later, 404, "not_found", "after the registration lapsed");
}

/// An unpair through the pairing module closes that pairing's sockets 4103
/// and leaves another pairing's socket open.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_real_unpair_closes_only_that_pairings_sockets_4103() {
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    let second = rig.cookies.mint("srv-a", "p2");
    let pairing = rig.pairing(&["p1", "p2"]);
    let mut first = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    let _first_up = seat.up.accept().await;
    let mut other = Browser::open(rig.port, "srv-a", Some(&second)).expect("upgrade");
    let mut other_up = seat.up.accept().await;
    assert_eq!(pairing.unpair(&["p1".to_owned()]).expect("unpaired"), 1);
    assert_eq!(first.read_close(), Some(4103));
    let frame = r#"{"schema_version":1,"id":"s1","type":"subscribe","data":{"topic":"inbox"}}"#;
    other.send_text(frame);
    assert_eq!(other_up.text().await, frame);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_expired_hex_gs_closes_the_socket_4104_before_anything_is_signed() {
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    let mut browser = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    let _socket = seat.up.accept().await;
    rig.cookies.revoke(&seat.cookie);
    browser.send_text(&input_frame(
        "c1",
        "press",
        r#"{"path":"a.md","control":"ok"}"#,
    ));
    assert_eq!(browser.read_close(), Some(4104));
    assert_none(&seat.up.calls("POST", "/gate/v1/input"), "nothing expected");
    assert_none(&rig.audit(), "nothing expected");
}

// ---------------------------------------------------------------------
// Input
// ---------------------------------------------------------------------

/// Each input action is one signed envelope, logged as `relay` with outcome
/// `signed` before the POST and followed by `delivered`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_input_frame_becomes_a_signed_post_logged_before_and_after() {
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    let at_post = Arc::new(std::sync::Mutex::new(Vec::<(usize, Value)>::new()));
    let chain = Arc::clone(&rig.fakes.audit);
    seat.up.script({
        let at_post = Arc::clone(&at_post);
        move |call| {
            let chain = chain
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let last = chain
                .line(chain.len() as u64)
                .and_then(|line| serde_json::from_slice::<Value>(line).ok())
                .unwrap_or(Value::Null);
            at_post
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push((chain.len(), last));
            ack_page(call)
        }
    });
    let mut browser = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    let _socket = seat.up.accept().await;

    let data = r#"{ "path":"plans/a.md",  "control":"ok" }"#;
    browser.send_text(&input_frame("c1", "press", data));
    let ack = data_of(&browser.read_text());
    assert_eq!(
        ack,
        json!({"schema_version": 1, "type": "ack", "re": "c1", "ok": true, "outcome": "applied"})
    );
    browser.send_text(&input_frame("c2", "thread.resolve", r#"{"thread":"t1"}"#));
    assert_eq!(data_of(&browser.read_text())["re"], json!("c2"));

    let posts = seat.up.calls("POST", "/gate/v1/input");
    assert_eq!(posts.len(), 2, "one envelope per input action");
    let (request, body) = rig.verified(&posts[0], "srv-a");
    assert_eq!(request.action.data.get(), data, "the data bytes as sent");
    assert_eq!(request.action.kind, "press");
    assert_eq!(
        (
            body.server_id.as_str(),
            body.epoch.as_str(),
            body.session_id.as_str()
        ),
        ("srv-a", EPOCH, SESSION)
    );
    assert_eq!(
        (body.pairing.as_str(), body.kid.as_str()),
        ("p1", rig.fakes.forger.kid())
    );
    assert_eq!(body.exp, body.iat + 60);
    assert_eq!(body.data_sha256, sha256_hex(data.as_bytes()));
    let (_, second) = rig.verified(&posts[1], "srv-a");
    assert_ne!(body.nonce, second.nonce);

    let seen = at_post.lock().expect("snapshots").clone();
    check_trail(&rig, &seen, &request, &body);
    let log = rig.fakes.audit.lock().expect("audit").to_bytes();
    let log = String::from_utf8_lossy(&log).into_owned();
    assert!(!log.contains("payloadType"), "an envelope was logged");
}

/// The same action sent twice makes two envelopes with two nonces, and a
/// session that verifies and keeps a nonce store applies the action once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn input_envelope_resent_applies_once() {
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    let receipt = Arc::new(Receipt::new(&rig.env, "srv-a"));
    seat.up.script({
        let receipt = Arc::clone(&receipt);
        move |call| receipt.answer(call)
    });
    let mut browser = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    let _socket = seat.up.accept().await;
    let frame = input_frame("c1", "press", r#"{"path":"a.md","control":"ok"}"#);
    for _ in 0..2 {
        browser.send_text(&frame);
        let ack = data_of(&browser.read_text());
        assert_eq!(
            (ack["ok"].clone(), ack["outcome"].clone()),
            (json!(true), json!("applied"))
        );
    }
    assert_eq!(receipt.effects(), ["c1"], "one effect for one action id");
    let posts = seat.up.calls("POST", "/gate/v1/input");
    assert_eq!(posts.len(), 2);
    let nonces: Vec<String> = posts
        .iter()
        .map(|call| rig.verified(call, "srv-a").1.nonce)
        .collect();
    assert_ne!(nonces[0], nonces[1], "a resend never reuses an envelope");

    // What leaves the relay cannot be replayed or altered.
    let http = reqwest::Client::new();
    let url = format!("http://127.0.0.1:{}/gate/v1/input", seat.up.port());
    let status = |body: Vec<u8>| {
        let (http, url, key) = (http.clone(), url.clone(), seat.secret.clone());
        async move {
            let answer = http
                .post(url)
                .header("authorization", format!("Bearer {key}"))
                .body(body)
                .send()
                .await
                .expect("a post");
            answer.status().as_u16()
        }
    };
    assert_eq!(
        status(posts[0].body.clone()).await,
        403,
        "the same nonce again"
    );
    let altered = |pointer: &str, value: Value| {
        let mut body: Value = serde_json::from_slice(&posts[1].body).expect("a body");
        *body.pointer_mut(pointer).expect("a field") = value;
        serde_json::to_vec(&body).expect("bytes")
    };
    for (what, body) in [
        (
            "data",
            altered("/action/data", json!({"path": "b.md", "control": "ok"})),
        ),
        ("kind", altered("/action/type", json!("thread.resolve"))),
        ("id", altered("/action/id", json!("c9"))),
    ] {
        assert_eq!(status(body).await, 403, "altered {what}");
    }
    assert_eq!(receipt.effects(), ["c1"]);
}

/// One grant signs and logs at most a bucket of input: 10 frames a second,
/// a burst of 20. A flood closes the socket with a policy code instead of
/// filling the audit log.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_flood_of_input_frames_closes_the_socket_with_policy() {
    const BURST: usize = 20;
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    seat.up.script(ack_page);
    let mut browser = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    let _socket = seat.up.accept().await;

    let started = std::time::Instant::now();
    let data = r#"{"path":"a.md","control":"ok"}"#;
    for n in 0..1_000 {
        if !browser.try_send_text(&input_frame(&format!("f{n}"), "press", data)) {
            break;
        }
    }
    assert_eq!(browser.read_close(), Some(1008), "a policy close");

    // The bucket refills 10 a second while the flood runs.
    let seconds = usize::try_from(started.elapsed().as_secs()).expect("a short run");
    let allowed = BURST + 10 * (seconds + 1);
    let posts = seat.up.calls("POST", "/gate/v1/input").len();
    let logged = rig
        .audit()
        .iter()
        .filter(|line| matches!(line.event, AuditEvent::Relay(_)))
        .count();
    assert!(posts >= BURST, "the burst is signed: {posts}");
    assert!(posts <= allowed, "{posts} posts for a bucket of {allowed}");
    assert_eq!(logged, posts, "one relay entry per signed frame, none more");
}

/// A burst inside the bucket signs and acks every frame and closes nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn input_frames_within_the_bucket_are_signed() {
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    seat.up.script(ack_page);
    let mut browser = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    let _socket = seat.up.accept().await;
    for n in 0..20 {
        browser.send_text(&input_frame(
            &format!("f{n}"),
            "press",
            r#"{"path":"a.md"}"#,
        ));
        assert_eq!(data_of(&browser.read_text())["outcome"], json!("applied"));
    }
    assert_eq!(seat.up.calls("POST", "/gate/v1/input").len(), 20);
}

/// A read-only session refuses the input with `policy`; the act stays logged
/// as signed and delivered as refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_read_only_session_answers_policy_and_the_ack_says_so() {
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    seat.up
        .script(|call| refusal_page(call, 403, "policy", "console is read-only"));
    let mut browser = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    let _socket = seat.up.accept().await;
    browser.send_text(&input_frame(
        "c1",
        "press",
        r#"{"path":"a.md","control":"ok"}"#,
    ));
    let ack = data_of(&browser.read_text());
    assert_eq!(ack["type"], json!("ack"));
    assert_eq!(ack["re"], json!("c1"));
    assert_eq!(ack["ok"], json!(false));
    assert_eq!(ack["outcome"], json!("not_applied"));
    assert_eq!(ack["error"]["class"], json!("policy"));
    assert!(
        ack["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("read-only")
    );
    let lines = rig.audit();
    assert_eq!(lines.len(), 2);
    let AuditEvent::Delivered(done) = &lines[1].event else {
        panic!("not delivered")
    };
    assert_eq!(done.outcome, Delivery::Refused);
}

/// A refusal that is only an error object (the session's body cap answers
/// 413 so) is acked the same way.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bare_error_object_from_the_session_is_acked_not_applied() {
    let rig = Rig::new().await;
    let mut seat = rig.seat("srv-a", "p1").await;
    seat.up
        .script(|_| error_page(413, "invalid_input", "the body is too large"));
    let mut browser = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    let _socket = seat.up.accept().await;
    browser.send_text(&input_frame(
        "c1",
        "press",
        r#"{"path":"a.md","control":"ok"}"#,
    ));
    let ack = data_of(&browser.read_text());
    assert_eq!(
        (ack["re"].clone(), ack["ok"].clone(), ack["outcome"].clone()),
        (json!("c1"), json!(false), json!("not_applied"))
    );
    assert_eq!(ack["error"]["class"], json!("invalid_input"));
    let lines = rig.audit();
    let AuditEvent::Delivered(done) = &lines[1].event else {
        panic!("not delivered")
    };
    assert_eq!(done.outcome, Delivery::Refused);
}

/// Paths and the links of the relayed console are rooted at `/`, and the
/// session serves them under `/gate/v1/c/`.
#[tokio::test]
async fn the_root_maps_onto_the_sessions_console_prefix() {
    let rig = Rig::new().await;
    let seat = rig.seat("srv-a", "p1").await;
    seat.up.script(|call| match call.path.as_str() {
        "/gate/v1/c/" => Page::new(
            200,
            "text/html",
            br#"<a href="/inbox">inbox</a><div data-ws="/ws/v1"></div>"#,
        ),
        _ => Page::json(404, &json!({})),
    });
    let reply = rig.fetch("srv-a", "/", &seat.cookie).await;
    assert_eq!(reply.status, 200);
    let page = String::from_utf8_lossy(&reply.body).into_owned();
    assert!(page.contains(r#"href="/inbox""#) && page.contains(r#"data-ws="/ws/v1""#));
    assert_eq!(seat.up.calls("GET", "/gate/v1/c/").len(), 1);
    assert_none(&seat.up.calls("GET", "/"), "nothing expected");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn input_to_an_unbound_session_is_a_conflict_and_signs_nothing() {
    let rig = Rig::new().await;
    let mut seat = rig.seat_with("srv-a", "p1", None).await;
    let mut browser = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    let _socket = seat.up.accept().await;
    browser.send_text(&input_frame(
        "c1",
        "press",
        r#"{"path":"a.md","control":"ok"}"#,
    ));
    let ack = data_of(&browser.read_text());
    assert_eq!(
        (ack["re"].clone(), ack["ok"].clone()),
        (json!("c1"), json!(false))
    );
    assert_eq!(ack["error"]["class"], json!("conflict"));
    assert_none(&seat.up.calls("POST", "/gate/v1/input"), "nothing expected");
    assert_none(&rig.audit(), "nothing was signed");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn input_the_session_does_not_answer_is_acked_unavailable_and_logged() {
    let rig = Rig::start(Settings { timeout: SILENCE }).await;
    let mut seat = rig.seat("srv-a", "p1").await;
    seat.up.script(|_| Page::hang());
    let mut browser = Browser::open(rig.port, "srv-a", Some(&seat.cookie)).expect("upgrade");
    let _socket = seat.up.accept().await;
    browser.send_text(&input_frame(
        "c1",
        "press",
        r#"{"path":"a.md","control":"ok"}"#,
    ));
    let ack = data_of(&browser.read_text());
    assert_eq!(
        (ack["re"].clone(), ack["ok"].clone()),
        (json!("c1"), json!(false))
    );
    assert!(
        ["unavailable", "timeout"].contains(&ack["error"]["class"].as_str().unwrap_or_default())
    );
    let lines = rig.audit();
    assert_eq!(lines.len(), 2);
    let AuditEvent::Delivered(done) = &lines[1].event else {
        panic!("not delivered")
    };
    assert_eq!(done.outcome, Delivery::Unavailable);
}
