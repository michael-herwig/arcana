//! The overview and the way into a session origin: the sessions listed with
//! their open decisions and the agent's text boxed, `/open` and the `enter`
//! device proof, the single-use ticket, the `hex_gs` grant and its death with
//! its pairing, and the overview stream.
//!
//! Sessions are the kit's `FakeSession`s, registered through the control
//! routes and polled for their summaries. Pairing is the real module, with
//! its real device proofs; the pairing's `Revoke` is the overview, as the
//! daemon wires it. HTTP runs in process behind `origin::checked`, so the
//! checks every browser request meets apply; the stream runs on a real
//! listener. Time is injected and no test sleeps. Keys, cookies and secrets
//! are made at run time.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Duration;

use hex::gate_daemon::overview::{self, Grants};
use hex::gate_daemon::state::GateState;
use serde_json::json;
use tower::ServiceExt;

#[path = "gate_common/mod.rs"]
mod common;

#[cfg(test)]
mod support {
    use std::io;
    use std::net::{Ipv4Addr, TcpStream};
    use std::path::Path;
    use std::sync::{Arc, Mutex, OnceLock, PoisonError};
    use std::time::{Duration, Instant};

    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::{HeaderMap, Request};
    use base64::Engine as _;
    use base64::prelude::BASE64_URL_SAFE_NO_PAD as B64;
    use hex::gate::proto::{Api, Client, RegisterRequest};
    use hex::gate_daemon::control::{Clock, Control, SessionTable};
    use hex::gate_daemon::origin::{self, BindError, Limits, NoCredentials};
    use hex::gate_daemon::overview::{Overview, Settings};
    use hex::gate_daemon::pair::{
        Offer, Opener, Os, Pairing, Platform, Revoke, Settings as PairSettings, Trigger, WallClock,
    };
    use hex::gate_daemon::state::StaticConfig;
    use hex_testkit::gate::{FakeSession, GateEnv, Reply as Scripted, SessionSpec, sha256_hex};
    use p256::ecdsa::signature::Signer;
    use p256::ecdsa::{Signature, SigningKey};
    use serde_json::{Value, json};
    use tokio::task::JoinHandle;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::error::Error as WsError;
    use tokio_tungstenite::tungstenite::handshake::HandshakeError;
    use tokio_tungstenite::tungstenite::protocol::Message as ClientMessage;
    use tokio_tungstenite::tungstenite::{WebSocket as ClientSocket, client};
    use tower::ServiceExt;

    use crate::common::state_fakes::fakes;

    pub(crate) const EPOCH: &str = "01J9ZEPOCH00000000000000AA";
    pub(crate) const CONTROL_PORT: u16 = 41_731;
    pub(crate) const DEFAULT_PORT: u16 = 7741;
    pub(crate) const BROWSER: &str = "Mozilla/5.0 (X11; Linux x86_64) Test/1.0";
    /// The longest a socket read waits for something that must arrive.
    const GUARD: Duration = Duration::from_secs(10);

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
            *self.offset.lock().unwrap_or_else(PoisonError::into_inner) += by;
        }
    }

    impl Clock for ManualClock {
        fn now(&self) -> Instant {
            self.base + *self.offset.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }

    struct FixedWall;

    impl WallClock for FixedWall {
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

    /// The pairing's `Revoke`, pointed at the overview once it exists.
    #[derive(Default)]
    struct Late(OnceLock<Arc<Overview>>);

    impl Revoke for Late {
        fn revoke(&self, pairing: &str, close_code: u16) {
            if let Some(overview) = self.0.get() {
                overview.revoke(pairing, close_code);
            }
        }
    }

    pub(crate) struct Reply {
        pub(crate) status: u16,
        pub(crate) headers: HeaderMap,
        pub(crate) body: Vec<u8>,
    }

    impl Reply {
        pub(crate) fn json(&self) -> Value {
            serde_json::from_slice(&self.body).unwrap_or(Value::Null)
        }

        pub(crate) fn text(&self) -> String {
            String::from_utf8_lossy(&self.body).into_owned()
        }

        pub(crate) fn header(&self, name: &str) -> Option<String> {
            self.headers
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
        }

        /// The class of the error object.
        pub(crate) fn class(&self) -> String {
            self.json()["error"]["class"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        }

        /// The value of the cookie `name` this reply sets.
        pub(crate) fn cookie(&self, name: &str) -> Option<String> {
            self.headers
                .get_all("set-cookie")
                .iter()
                .filter_map(|value| value.to_str().ok())
                .find_map(|line| {
                    line.split(';')
                        .next()?
                        .strip_prefix(&format!("{name}="))
                        .map(str::to_owned)
                })
        }

        /// The whole `Set-Cookie` line of the cookie `name`.
        pub(crate) fn cookie_line(&self, name: &str) -> Option<String> {
            self.headers
                .get_all("set-cookie")
                .iter()
                .filter_map(|value| value.to_str().ok())
                .find(|line| line.starts_with(&format!("{name}=")))
                .map(str::to_owned)
        }
    }

    /// A browser's key: a P-256 key made at run time, as `WebCrypto` makes one.
    pub(crate) struct Device {
        key: SigningKey,
    }

    impl Device {
        pub(crate) fn new() -> Self {
            loop {
                let mut seed = [0u8; 32];
                getrandom::fill(&mut seed).expect("random bytes");
                if let Ok(key) = SigningKey::from_slice(&seed) {
                    return Self { key };
                }
            }
        }

        fn jwk(&self) -> Value {
            let point = self.key.verifying_key().to_sec1_point(false);
            let bytes = point.as_bytes();
            json!({
                "kty": "EC",
                "crv": "P-256",
                "x": B64.encode(&bytes[1..33]),
                "y": B64.encode(&bytes[33..65]),
            })
        }

        /// The signature of the device proof, as the page sends it.
        pub(crate) fn proof(&self, purpose: &str, nonce: &str, binding: &str) -> String {
            let message = format!("hex-gate.device.v1\n{purpose}\n{nonce}\n{binding}");
            let signature: Signature = self.key.sign(message.as_bytes());
            B64.encode(signature.to_bytes())
        }
    }

    /// A browser that completed pairing.
    pub(crate) struct Paired {
        pub(crate) id: String,
        pub(crate) cookie: String,
        pub(crate) device: Device,
    }

    /// What a registered session answers `GET /gate/v1/summary` with.
    pub(crate) fn summary(server_id: &str, worktree: &str, decisions: &[(&str, &str)]) -> Value {
        let open: Vec<Value> = decisions
            .iter()
            .enumerate()
            .map(|(at, (class, title))| {
                json!({
                    "id": format!("d{at}"),
                    "class": class,
                    "title": title,
                    "created": "2027-01-15T08:00:00Z",
                })
            })
            .collect();
        json!({
            "schema_version": 1,
            "server_id": server_id,
            "session_id": format!("sess-{server_id}"),
            "worktree": worktree,
            "client": {"name": "claude", "version": "2"},
            "state": "live",
            "read_only": false,
            "total": open.len(),
            "decisions": open,
            "inbox": {"pending": 0},
            "truncated": false,
        })
    }

    /// A secret that differs per label.
    fn secret(label: &str) -> String {
        sha256_hex(format!("hex-gate.overview.test\0{label}").as_bytes())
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

    pub(crate) struct Rig {
        _env: GateEnv,
        pub(crate) table: Arc<SessionTable>,
        /// The clock of the overview's tickets and grants.
        pub(crate) clock: Arc<ManualClock>,
        pub(crate) pairing: Arc<Pairing>,
        pub(crate) overview: Arc<Overview>,
        pub(crate) port: u16,
        pair_direct: Router,
        gate: Router,
        session: Router,
        control: Router,
        token: String,
        sessions: Vec<FakeSession>,
        server: Option<JoinHandle<io::Result<()>>>,
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            if let Some(server) = &self.server {
                server.abort();
            }
        }
    }

    impl Rig {
        pub(crate) async fn new() -> Self {
            Self::build(false).await
        }

        /// A rig whose gate routes answer on a real listener.
        pub(crate) async fn listening() -> Self {
            Self::build(true).await
        }

        async fn build(listening: bool) -> Self {
            let env = GateEnv::new().expect("env");
            let (listeners, port) = if listening {
                let (listeners, port) = bind_any().await;
                (Some(listeners), port)
            } else {
                (None, DEFAULT_PORT)
            };
            let config = StaticConfig {
                port,
                ..StaticConfig::default()
            };
            let (base, _fakes) = fakes(config);
            let table = Arc::new(SessionTable::new(Arc::new(ManualClock::new())));
            let mut state = (*base).clone();
            state.registry = table.clone();
            let state = Arc::new(state);

            let late = Arc::new(Late::default());
            let pairing = Pairing::new(
                PairSettings {
                    state_dir: env.state_dir(),
                    run_dir: env.run_dir(),
                    platform: Platform {
                        os: Os::Linux,
                        display: true,
                        wsl: false,
                        ssh: false,
                        macos_major: None,
                    },
                    opener: Arc::new(NoBrowser),
                    clock: Arc::new(FixedWall),
                    revoke: late.clone(),
                },
                &state,
            )
            .expect("a pairing module");
            let clock = Arc::new(ManualClock::new());
            let overview = Overview::new(
                Arc::clone(&state),
                Arc::clone(&table),
                pairing.clone(),
                Settings {
                    clock: clock.clone(),
                },
            );
            late.0.set(Arc::clone(&overview)).ok();

            let gate = origin::checked(
                Router::new()
                    .merge(pairing.router())
                    .merge(overview.router()),
                &state,
                Arc::new(NoCredentials),
            );
            let session = origin::checked(overview.enter_router(), &state, Arc::new(NoCredentials));
            let server = listeners.map(|listeners| {
                tokio::spawn(origin::serve(
                    listeners,
                    gate.clone(),
                    Limits::default(),
                    std::future::pending(),
                ))
            });
            let token = secret("control-token");
            let control =
                Control::new(Arc::clone(&state), Arc::clone(&table), &token, CONTROL_PORT).router();
            Self {
                _env: env,
                table,
                clock,
                pair_direct: pairing.router(),
                pairing,
                overview,
                port,
                gate,
                session,
                control,
                token,
                sessions: Vec::new(),
                server,
            }
        }

        pub(crate) fn gate_host(&self) -> String {
            format!("hex-gate.localhost:{}", self.port)
        }

        pub(crate) fn localhost(&self) -> String {
            format!("localhost:{}", self.port)
        }

        pub(crate) fn session_host(&self, server_id: &str) -> String {
            format!("s-{server_id}.hex-gate.localhost:{}", self.port)
        }

        // ----------------------------------------------------- sessions

        /// Starts a fake session, registers it and scripts its summary.
        /// Nothing is polled: call [`Rig::poll`].
        pub(crate) async fn add_session(
            &mut self,
            server_id: &str,
            worktree: &str,
            decisions: &[(&str, &str)],
        ) {
            let key = secret(server_id);
            let session = FakeSession::start(SessionSpec::new(server_id, EPOCH, &key))
                .expect("a fake session");
            session.script(
                "GET",
                "/gate/v1/summary",
                Scripted::json(200, &summary(server_id, worktree, decisions)),
            );
            let request = RegisterRequest {
                server_id: server_id.to_owned(),
                epoch: EPOCH.to_owned(),
                port: session.port(),
                session_id: Some(format!("sess-{server_id}")),
                worktree: worktree.to_owned(),
                common_dir: format!("{worktree}/.git"),
                client: Client {
                    name: "claude".to_owned(),
                    version: "2".to_owned(),
                },
                api: Api {
                    ws: 1,
                    hook: 1,
                    gate: 1,
                },
                version: "0.1.0".to_owned(),
                pid: 4242,
                gate_secret: key,
            };
            let body = serde_json::to_vec(&request).expect("a register body");
            let http = Request::builder()
                .method("POST")
                .uri("/control/v1/register")
                .header("host", format!("127.0.0.1:{CONTROL_PORT}"))
                .header("authorization", format!("Bearer {}", self.token))
                .header("content-type", "application/json")
                .body(Body::from(body))
                .expect("a control request");
            let Ok(response) = self.control.clone().oneshot(http).await;
            assert_eq!(response.status().as_u16(), 200, "{server_id} registers");
            self.sessions.push(session);
        }

        /// Answers `server_id`'s summary with `decisions` from now on.
        pub(crate) fn script(&self, server_id: &str, worktree: &str, decisions: &[(&str, &str)]) {
            let session = self
                .sessions
                .iter()
                .find(|session| session.spec().server_id == server_id)
                .expect("a registered session");
            session.script(
                "GET",
                "/gate/v1/summary",
                Scripted::json(200, &summary(server_id, worktree, decisions)),
            );
        }

        /// The port `server_id`'s fake session listens on.
        pub(crate) fn sessions_port(&self, server_id: &str) -> Option<u16> {
            self.sessions
                .iter()
                .find(|session| session.spec().server_id == server_id)
                .map(FakeSession::port)
        }

        pub(crate) async fn poll(&self) {
            self.table.poll().await;
        }

        // ------------------------------------------------------- requests

        async fn send(
            router: &Router,
            method: &str,
            host: &str,
            path: &str,
            headers: &[(&str, String)],
            body: Vec<u8>,
        ) -> Reply {
            let mut builder = Request::builder()
                .method(method)
                .uri(path)
                .header("host", host)
                .header("user-agent", BROWSER);
            for (name, value) in headers {
                builder = builder.header(*name, value.as_str());
            }
            let request = builder.body(Body::from(body)).expect("a request");
            let Ok(response) = router.clone().oneshot(request).await;
            let (parts, body) = response.into_parts();
            Reply {
                status: parts.status.as_u16(),
                headers: parts.headers,
                body: to_bytes(body, 1 << 24).await.expect("a body").to_vec(),
            }
        }

        /// A navigation on `host` of the gate, with the gate cookie if given.
        pub(crate) async fn get_on(&self, host: &str, path: &str, cookie: Option<&str>) -> Reply {
            let mut headers = vec![("sec-fetch-site", "none".to_owned())];
            if let Some(value) = cookie {
                headers.push(("cookie", format!("hex_gate={value}")));
            }
            Self::send(&self.gate, "GET", host, path, &headers, Vec::new()).await
        }

        pub(crate) async fn get(&self, path: &str, cookie: Option<&str>) -> Reply {
            self.get_on(&self.gate_host(), path, cookie).await
        }

        /// A same-origin POST of the page's script on `host`.
        pub(crate) async fn post_on(
            &self,
            host: &str,
            path: &str,
            cookie: Option<&str>,
            body: &Value,
        ) -> Reply {
            let mut headers = vec![
                ("content-type", "application/json".to_owned()),
                ("accept", "application/json".to_owned()),
                ("origin", format!("http://{host}")),
                ("sec-fetch-site", "same-origin".to_owned()),
            ];
            if let Some(value) = cookie {
                headers.push(("cookie", format!("hex_gate={value}")));
            }
            Self::send(
                &self.gate,
                "POST",
                host,
                path,
                &headers,
                body.to_string().into_bytes(),
            )
            .await
        }

        pub(crate) async fn post(&self, path: &str, cookie: Option<&str>, body: &Value) -> Reply {
            self.post_on(&self.gate_host(), path, cookie, body).await
        }

        /// A fresh challenge of the paired browser.
        pub(crate) async fn challenge(&self, cookie: &str) -> String {
            let reply = self
                .post("/api/v1/challenge", Some(cookie), &json!({}))
                .await;
            assert_eq!(reply.status, 200, "{}", reply.text());
            reply.json()["nonce"].as_str().expect("a nonce").to_owned()
        }

        /// `POST /api/v1/enter` with a proof `purpose` bound to `binding`.
        pub(crate) async fn enter_with(
            &self,
            who: &Paired,
            server_id: &str,
            path: &str,
            purpose: &str,
            binding: &str,
        ) -> Reply {
            let nonce = self.challenge(&who.cookie).await;
            let signature = who.device.proof(purpose, &nonce, binding);
            self.post(
                "/api/v1/enter",
                Some(&who.cookie),
                &json!({
                    "server_id": server_id,
                    "path": path,
                    "nonce": nonce,
                    "signature": signature,
                }),
            )
            .await
        }

        /// A well-formed `enter`: the proof is the `enter` purpose bound to the server.
        pub(crate) async fn enter(&self, who: &Paired, server_id: &str, path: &str) -> Reply {
            self.enter_with(who, server_id, path, "enter", server_id)
                .await
        }

        /// The URL a good `enter` answers with.
        pub(crate) async fn ticket_url(&self, who: &Paired, server_id: &str, path: &str) -> String {
            let reply = self.enter(who, server_id, path).await;
            assert_eq!(reply.status, 200, "{}", reply.text());
            reply.json()["url"].as_str().expect("a url").to_owned()
        }

        /// Navigates to `url` as the browser does: no cookie, the host the URL names.
        pub(crate) async fn follow(&self, url: &str) -> Reply {
            let rest = url.strip_prefix("http://").expect("an http url");
            let (host, target) = rest.split_once('/').expect("a path");
            let headers = [("sec-fetch-site", "same-site".to_owned())];
            Self::send(
                &self.session,
                "GET",
                host,
                &format!("/{target}"),
                &headers,
                Vec::new(),
            )
            .await
        }

        /// A browser on the session host of `server_id` asking for `/_gate/enter?query`.
        pub(crate) async fn enter_route(&self, server_id: &str, query: &str) -> Reply {
            let headers = [("sec-fetch-site", "same-site".to_owned())];
            Self::send(
                &self.session,
                "GET",
                &self.session_host(server_id),
                &format!("/_gate/enter?{query}"),
                &headers,
                Vec::new(),
            )
            .await
        }

        /// The `hex_gs` value of a good redemption of `url`.
        pub(crate) async fn gs_cookie(&self, url: &str) -> String {
            let reply = self.follow(url).await;
            assert_eq!(reply.status, 303, "{}", reply.text());
            reply.cookie("hex_gs").expect("a hex_gs cookie")
        }

        // ------------------------------------------------------- pairing

        /// Pairs a browser with a fresh key, through the real pairing routes.
        pub(crate) async fn pair_in(&self) -> Paired {
            let device = Device::new();
            let host = self.gate_host();
            let Offer::Opened { file } = self.pairing.offer(Trigger::Cli) else {
                panic!("an offer was expected");
            };
            let page = std::fs::read_to_string(file).expect("the file page");
            let code = page
                .split_once("name=\"code\" value=\"")
                .and_then(|(_, rest)| rest.split_once('"'))
                .expect("a code field")
                .0
                .to_owned();
            let form = [
                (
                    "content-type",
                    "application/x-www-form-urlencoded".to_owned(),
                ),
                ("accept", "text/html".to_owned()),
            ];
            let reply = Self::send(
                &self.pair_direct,
                "POST",
                &host,
                "/pair",
                &form,
                format!("code={code}").into_bytes(),
            )
            .await;
            assert_eq!(reply.status, 200, "{}", reply.text());
            let token = reply
                .text()
                .split_once("<meta name=\"hex-finish\" content=\"")
                .and_then(|(_, rest)| rest.split_once('"').map(|(token, _)| token.to_owned()))
                .expect("a finish token on the page");
            let finish = Self::send(
                &self.pair_direct,
                "POST",
                &host,
                "/pair/finish",
                &[
                    ("content-type", "application/json".to_owned()),
                    ("accept", "application/json".to_owned()),
                ],
                json!({"token": token, "jwk": device.jwk()})
                    .to_string()
                    .into_bytes(),
            )
            .await;
            assert_eq!(finish.status, 200, "{}", finish.text());
            let id = finish.json()["pairing"]
                .as_str()
                .expect("a pairing id")
                .to_owned();
            let cookie = finish.cookie("hex_gate").expect("a cookie");
            Paired { id, cookie, device }
        }
    }

    // -----------------------------------------------------------------
    // The overview stream: a blocking client
    // -----------------------------------------------------------------

    pub(crate) struct Socket {
        socket: ClientSocket<TcpStream>,
    }

    impl Socket {
        /// Upgrades `/ws/v1` on the gate host; `Err` is the refusing status
        /// (0 when the failure is not an HTTP refusal).
        pub(crate) fn open(
            port: u16,
            cookie: Option<&str>,
            origin: Option<&str>,
        ) -> Result<Self, u16> {
            tokio::task::block_in_place(|| {
                let host = format!("hex-gate.localhost:{port}");
                let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("connects");
                stream.set_read_timeout(Some(GUARD)).expect("a timeout");
                let mut request = format!("ws://{host}/ws/v1")
                    .into_client_request()
                    .expect("a request");
                let headers = request.headers_mut();
                let mut put = |name: &'static str, value: String| {
                    headers.insert(name, value.parse().expect("a header value"));
                };
                put(
                    "Origin",
                    origin.map_or_else(|| format!("http://{host}"), str::to_owned),
                );
                put("Sec-Fetch-Site", "same-origin".to_owned());
                if let Some(value) = cookie {
                    put("Cookie", format!("hex_gate={value}"));
                }
                match client(request, stream) {
                    Ok((socket, _)) => Ok(Self { socket }),
                    Err(HandshakeError::Failure(WsError::Http(response))) => {
                        Err(response.status().as_u16())
                    }
                    Err(error) => {
                        eprintln!("the upgrade failed: {error}");
                        Err(0)
                    }
                }
            })
        }

        pub(crate) fn read_json(&mut self) -> Value {
            tokio::task::block_in_place(|| {
                loop {
                    match self.socket.read() {
                        Ok(ClientMessage::Text(text)) => {
                            return serde_json::from_str(text.as_str()).expect("a json frame");
                        }
                        Ok(ClientMessage::Ping(_) | ClientMessage::Pong(_)) => {}
                        other => panic!("no text frame: {other:?}"),
                    }
                }
            })
        }

        /// The code the socket closes with; `None` when it ends with no close frame.
        pub(crate) fn read_close(&mut self) -> Option<u16> {
            tokio::task::block_in_place(|| {
                loop {
                    match self.socket.read() {
                        Ok(ClientMessage::Close(frame)) => return frame.map(|f| u16::from(f.code)),
                        Ok(_) => {}
                        Err(_) => return None,
                    }
                }
            })
        }
    }
}

use support::{Paired, Reply, Rig, Socket};

/// The `content` of `<meta name="NAME" content="…">`.
fn meta(page: &str, name: &str) -> Option<String> {
    let (_, rest) = page.split_once(&format!("<meta name=\"{name}\" content=\""))?;
    Some(rest.split_once('"')?.0.to_owned())
}

/// True when `text` sits straight after the opening tag of an agent-text box.
fn boxed(page: &str, text: &str) -> bool {
    let Some(at) = page.find(text) else {
        return false;
    };
    let head = page.get(..at).unwrap_or_default();
    head.rfind('<')
        .and_then(|open| head.get(open..))
        .is_some_and(|tag| tag.ends_with('>') && tag.contains("data-agent-text"))
}

fn assert_error(reply: &Reply, status: u16, class: &str, what: &str) {
    assert_eq!(reply.status, status, "{what}: {}", reply.text());
    assert_eq!(reply.class(), class, "{what}");
}

const SCRIPT_TITLE: &str = "<script>alert(1)</script>";
const SCRIPT_ESCAPED: &str = "&lt;script&gt;alert(1)&lt;/script&gt;";
const IMG_TITLE: &str = "Fix a & b <img src=x onerror=alert(2)>";
const IMG_ESCAPED: &str = "Fix a &amp; b &lt;img src=x onerror=alert(2)&gt;";

/// Two live sessions with one open decision each, polled.
async fn two_sessions() -> (Rig, Paired) {
    let mut rig = Rig::new().await;
    rig.add_session("srv-a", "/work/a", &[("one_way", SCRIPT_TITLE)])
        .await;
    rig.add_session("srv-b", "/work/b", &[("two_way", IMG_TITLE)])
        .await;
    rig.poll().await;
    let who = rig.pair_in().await;
    (rig, who)
}

// ------------------------------------------------------------------ routes

/// The module routers on an unwired state refuse a request that carries no
/// pairing; none answers 501.
#[tokio::test]
async fn the_unwired_routers_refuse_instead_of_501() {
    let state = Arc::new(GateState::unwired());
    let gate = overview::router(Arc::clone(&state));
    for (method, path) in [
        ("GET", "/"),
        ("GET", "/open/abc"),
        ("GET", "/api/v1/sessions"),
        ("POST", "/api/v1/enter"),
        ("GET", "/ws/v1"),
    ] {
        let request = axum::http::Request::builder()
            .method(method)
            .uri(path)
            .header("host", "hex-gate.localhost:7741")
            .body(axum::body::Body::empty())
            .expect("a request");
        let Ok(response) = gate.clone().oneshot(request).await;
        assert_eq!(response.status().as_u16(), 401, "{method} {path}");
    }
    let request = axum::http::Request::builder()
        .uri("/_gate/enter?t=none&next=/")
        .header("host", "s-abc.hex-gate.localhost:7741")
        .body(axum::body::Body::empty())
        .expect("a request");
    let Ok(response) = overview::enter_router(state).oneshot(request).await;
    assert_eq!(response.status().as_u16(), 401, "/_gate/enter");
}

#[tokio::test]
async fn every_gate_route_refuses_a_browser_that_is_not_paired() {
    let (rig, who) = two_sessions().await;
    let stranger = "0".repeat(64);
    for cookie in [None, Some(stranger.as_str())] {
        for path in ["/", "/api/v1/sessions", "/open/srv-a"] {
            let reply = rig.get(path, cookie).await;
            assert_eq!(reply.status, 401, "GET {path} {cookie:?}");
            assert!(!reply.text().contains("srv-a"), "{path} leaks a session");
        }
        let reply = rig
            .post(
                "/api/v1/enter",
                cookie,
                &json!({"server_id": "srv-a", "path": "/", "nonce": "n", "signature": "s"}),
            )
            .await;
        assert_error(&reply, 401, "unauthorized", "enter");
    }
    // The paired cookie on the session host reaches nothing of the gate.
    let ticket_less = rig.enter_route("srv-a", "t=x").await;
    assert_eq!(ticket_less.status, 401);
    assert_eq!(
        rig.get("/api/v1/sessions", Some(&who.cookie)).await.status,
        200
    );
}

// ---------------------------------------------------------------- the list

/// S-3303.
#[tokio::test]
async fn the_overview_lists_both_sessions_and_boxes_the_agents_text() {
    let (rig, who) = two_sessions().await;
    let reply = rig.get("/", Some(&who.cookie)).await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    assert!(
        reply
            .header("content-type")
            .is_some_and(|value| value.starts_with("text/html"))
    );
    let page = reply.text();
    for session in ["srv-a", "srv-b"] {
        assert!(page.contains(session), "{session} is listed");
    }
    for worktree in ["/work/a", "/work/b"] {
        assert!(boxed(&page, worktree), "{worktree} is boxed");
    }
    for (raw, escaped) in [(SCRIPT_TITLE, SCRIPT_ESCAPED), (IMG_TITLE, IMG_ESCAPED)] {
        assert!(boxed(&page, escaped), "{escaped} is escaped and boxed");
        assert!(!page.contains(raw), "{raw} reaches the page raw");
    }
    assert!(!page.contains("<img"), "no element came from agent text");
    assert!(
        !page.contains("<script>alert"),
        "no script came from agent text"
    );
    assert!(page.contains("Written by the agent, not verified"));
}

/// An authenticated gate page re-issues the pairing cookie, so a browser in
/// daily use keeps its 30 days; a refused request sets none.
#[tokio::test]
async fn the_overview_pages_reissue_the_gate_cookie() {
    let (rig, who) = two_sessions().await;
    let want = format!(
        "hex_gate={}; Path=/; HttpOnly; SameSite=Strict; Max-Age=2592000",
        who.cookie
    );
    for path in ["/", "/open/srv-a"] {
        let reply = rig.get(path, Some(&who.cookie)).await;
        assert_eq!(reply.status, 200, "{path}");
        assert_eq!(
            reply.cookie_line("hex_gate").as_deref(),
            Some(want.as_str()),
            "{path}"
        );
    }
    let stranger = "0".repeat(64);
    for path in ["/", "/open/srv-a"] {
        let reply = rig.get(path, Some(&stranger)).await;
        assert_eq!(reply.status, 401, "{path}");
        assert!(reply.cookie_line("hex_gate").is_none(), "{path}");
    }
}

#[tokio::test]
async fn the_sessions_api_lists_every_registered_session_by_id() {
    let (mut rig, who) = two_sessions().await;
    // A session that never answered its summary is still listed.
    rig.add_session("srv-c", "/work/c", &[("two_way", "never polled")])
        .await;
    let reply = rig.get("/api/v1/sessions", Some(&who.cookie)).await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    assert_eq!(
        reply.json(),
        json!({
            "schema_version": 1,
            "sessions": [
                {
                    "server_id": "srv-a",
                    "session_id": "sess-srv-a",
                    "worktree": "/work/a",
                    "state": "live",
                    "total": 1,
                    "decisions": [{
                        "id": "d0",
                        "class": "one_way",
                        "title": SCRIPT_TITLE,
                        "created": "2027-01-15T08:00:00Z",
                    }],
                },
                {
                    "server_id": "srv-b",
                    "session_id": "sess-srv-b",
                    "worktree": "/work/b",
                    "state": "live",
                    "total": 1,
                    "decisions": [{
                        "id": "d0",
                        "class": "two_way",
                        "title": IMG_TITLE,
                        "created": "2027-01-15T08:00:00Z",
                    }],
                },
                {
                    "server_id": "srv-c",
                    "session_id": "sess-srv-c",
                    "worktree": "/work/c",
                    "state": "live",
                    "total": 0,
                    "decisions": [],
                },
            ],
        })
    );
}

#[tokio::test]
async fn the_gate_host_opens_through_the_gate_and_localhost_links_the_sessions_own_urls() {
    let (rig, who) = two_sessions().await;
    let own = |id: &str| {
        let port = rig
            .sessions_port(id)
            .unwrap_or_else(|| panic!("{id} is registered"));
        format!("href=\"http://127.0.0.1:{port}/\"")
    };

    let gate = rig.get("/", Some(&who.cookie)).await.text();
    for id in ["srv-a", "srv-b"] {
        assert!(gate.contains(&format!("href=\"/open/{id}\"")), "{id} opens");
        assert!(!gate.contains(&own(id)), "{id} has no direct link here");
    }

    let local = rig
        .get_on(&rig.localhost(), "/", Some(&who.cookie))
        .await
        .text();
    for id in ["srv-a", "srv-b"] {
        assert!(local.contains(&own(id)), "{id} links its own URL");
        assert!(!local.contains("/open/"), "no relay exists on localhost");
    }
    assert!(local.contains("Session pages need the host hex-gate.localhost"));
}

#[tokio::test]
async fn localhost_has_no_session_origins_to_enter() {
    let (rig, who) = two_sessions().await;
    let host = rig.localhost();
    let open = rig.get_on(&host, "/open/srv-a", Some(&who.cookie)).await;
    assert_error(&open, 409, "conflict", "open on localhost");
    let nonce = rig.challenge(&who.cookie).await;
    let signature = who.device.proof("enter", &nonce, "srv-a");
    let enter = rig
        .post_on(
            &host,
            "/api/v1/enter",
            Some(&who.cookie),
            &json!({"server_id": "srv-a", "path": "/", "nonce": nonce, "signature": signature}),
        )
        .await;
    assert_error(&enter, 409, "conflict", "enter on localhost");
}

// -------------------------------------------------------------------- open

#[tokio::test]
async fn open_serves_the_page_that_runs_the_enter_proof() {
    let (rig, who) = two_sessions().await;
    let reply = rig.get("/open/srv-a?path=/inbox", Some(&who.cookie)).await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    let page = reply.text();
    assert_eq!(meta(&page, "hex-server").as_deref(), Some("srv-a"));
    assert_eq!(meta(&page, "hex-path").as_deref(), Some("/inbox"));
    assert!(
        page.contains("<script"),
        "the proof runs in the page's script"
    );

    let bare = rig.get("/open/srv-b", Some(&who.cookie)).await.text();
    assert_eq!(meta(&bare, "hex-path").as_deref(), Some("/"));
}

#[tokio::test]
async fn open_refuses_an_unknown_session_and_a_path_off_the_allowlist() {
    let (rig, who) = two_sessions().await;
    let unknown = rig.get("/open/srv-z", Some(&who.cookie)).await;
    assert_error(&unknown, 404, "not_found", "unknown session");
    for path in [
        "/gate/v1/summary",
        "/r/../x",
        "//evil.example",
        "https://evil.example/",
    ] {
        let reply = rig
            .get(&format!("/open/srv-a?path={path}"), Some(&who.cookie))
            .await;
        assert_error(&reply, 400, "invalid_input", path);
    }
}

// ------------------------------------------------------------------- enter

#[tokio::test]
async fn enter_answers_the_session_origin_url_with_a_ticket() {
    let (rig, who) = two_sessions().await;
    let reply = rig.enter(&who, "srv-a", "/inbox").await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    let url = reply.json()["url"].as_str().expect("a url").to_owned();
    let prefix = format!("http://{}/_gate/enter?t=", rig.session_host("srv-a"));
    let query = url
        .strip_prefix(&prefix)
        .expect("the session origin's enter URL");
    let (ticket, next) = query.split_once("&next=").expect("a next");
    assert!(ticket.len() >= 32 && ticket.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(next, "%2Finbox");
    let again = rig.ticket_url(&who, "srv-a", "/inbox").await;
    assert_ne!(again, url, "every ticket is new");
}

#[tokio::test]
async fn enter_refuses_a_proof_that_is_not_for_this_server_and_purpose() {
    let (rig, who) = two_sessions().await;
    let wrong_server = rig.enter_with(&who, "srv-a", "/", "enter", "srv-b").await;
    assert_error(
        &wrong_server,
        401,
        "unauthorized",
        "proof bound to another server",
    );
    let wrong_purpose = rig.enter_with(&who, "srv-a", "/", "consent", "srv-a").await;
    assert_error(
        &wrong_purpose,
        401,
        "unauthorized",
        "proof of another purpose",
    );

    let other = rig.pair_in().await;
    let nonce = rig.challenge(&who.cookie).await;
    let signature = other.device.proof("enter", &nonce, "srv-a");
    let foreign = rig
        .post(
            "/api/v1/enter",
            Some(&who.cookie),
            &json!({"server_id": "srv-a", "path": "/", "nonce": nonce, "signature": signature}),
        )
        .await;
    assert_error(&foreign, 401, "unauthorized", "another browser's key");

    let missing = rig
        .post(
            "/api/v1/enter",
            Some(&who.cookie),
            &json!({"server_id": "srv-a", "path": "/"}),
        )
        .await;
    assert_eq!(missing.status, 400, "{}", missing.text());
}

#[tokio::test]
async fn enter_consumes_the_challenge() {
    let (rig, who) = two_sessions().await;
    let nonce = rig.challenge(&who.cookie).await;
    let body = json!({
        "server_id": "srv-a",
        "path": "/",
        "nonce": nonce,
        "signature": who.device.proof("enter", &nonce, "srv-a"),
    });
    assert_eq!(
        rig.post("/api/v1/enter", Some(&who.cookie), &body)
            .await
            .status,
        200
    );
    let again = rig.post("/api/v1/enter", Some(&who.cookie), &body).await;
    assert_error(&again, 401, "unauthorized", "a challenge used twice");
}

#[tokio::test]
async fn enter_refuses_an_unknown_session_and_a_path_off_the_allowlist() {
    let (rig, who) = two_sessions().await;
    let unknown = rig.enter(&who, "srv-z", "/").await;
    assert_error(&unknown, 404, "not_found", "unknown session");
    for path in [
        "/gate/v1/summary",
        "/r/../x",
        "//evil.example",
        "/r/a%2Fb",
        "/_gate/enter",
    ] {
        let reply = rig.enter(&who, "srv-a", path).await;
        assert_error(&reply, 400, "invalid_input", path);
    }
}

// ------------------------------------------------------- the ticket and hex_gs

/// `overview::ticket_single_use`.
#[tokio::test]
async fn ticket_single_use() {
    let (rig, who) = two_sessions().await;
    let url = rig.ticket_url(&who, "srv-a", "/inbox").await;

    let first = rig.follow(&url).await;
    assert_eq!(first.status, 303, "{}", first.text());
    assert_eq!(first.header("location").as_deref(), Some("/inbox"));
    assert!(first.cookie("hex_gs").is_some());

    let second = rig.follow(&url).await;
    assert_error(&second, 401, "unauthorized", "the ticket twice");
    assert!(
        second.cookie("hex_gs").is_none(),
        "a spent ticket sets no cookie"
    );
}

#[tokio::test]
async fn a_ticket_lives_30_seconds() {
    let (rig, who) = two_sessions().await;
    let early = rig.ticket_url(&who, "srv-a", "/").await;
    let late = rig.ticket_url(&who, "srv-a", "/").await;

    rig.clock.advance(Duration::from_millis(29_999));
    assert_eq!(rig.follow(&early).await.status, 303);

    rig.clock.advance(Duration::from_millis(1));
    let expired = rig.follow(&late).await;
    assert_error(&expired, 401, "unauthorized", "a ticket at 30 s");
    assert!(expired.cookie("hex_gs").is_none());
}

#[tokio::test]
async fn a_ticket_opens_only_the_session_it_was_made_for() {
    let (rig, who) = two_sessions().await;
    let url = rig.ticket_url(&who, "srv-a", "/").await;
    let query = url.split_once('?').expect("a query").1;
    let other = rig.enter_route("srv-b", query).await;
    assert_error(
        &other,
        401,
        "unauthorized",
        "a ticket on another session's host",
    );
    assert!(other.cookie("hex_gs").is_none());
}

#[tokio::test]
async fn a_made_up_ticket_opens_nothing() {
    let (rig, _) = two_sessions().await;
    for query in [
        "",
        "t=",
        "t=nope&next=/",
        &format!("t={}&next=/", "a".repeat(64)),
    ] {
        let reply = rig.enter_route("srv-a", query).await;
        assert_error(&reply, 401, "unauthorized", query);
        assert!(reply.cookie("hex_gs").is_none(), "{query}");
    }
}

#[tokio::test]
async fn next_must_pass_the_relays_allowlist() {
    let (rig, who) = two_sessions().await;
    for next in [
        "/",
        "/inbox",
        "/inbox/x",
        "/activity",
        "/r/abc",
        "/t/abc",
        "/f/a/b",
        "/assets/x.js",
        "/ws/v1",
    ] {
        let url = rig.ticket_url(&who, "srv-a", next).await;
        let reply = rig.follow(&url).await;
        assert_eq!(reply.status, 303, "{next}");
        assert_eq!(reply.header("location").as_deref(), Some(next));
    }
    // The ticket's own URL can be edited on the way: the redeeming route checks too.
    for next in [
        "https://evil.example/",
        "//evil.example",
        "/gate/v1/summary",
        "/r/../x",
        "/r/a%2Fb",
        "/r//x",
        "\\evil",
    ] {
        let url = rig.ticket_url(&who, "srv-a", "/").await;
        let query = url
            .split_once("&next=")
            .expect("a next")
            .0
            .split_once('?')
            .expect("a query")
            .1;
        let encoded = next.bytes().fold(String::new(), |mut text, byte| {
            // Writing to a `String` cannot fail.
            let _ = write!(text, "%{byte:02X}");
            text
        });
        let reply = rig
            .enter_route("srv-a", &format!("{query}&next={encoded}"))
            .await;
        assert_eq!(reply.status, 400, "{next}: {}", reply.text());
        assert!(reply.cookie("hex_gs").is_none(), "{next}");
    }
    let without = rig.ticket_url(&who, "srv-a", "/").await;
    let query = without
        .split_once("&next=")
        .expect("a next")
        .0
        .split_once('?')
        .expect("a query")
        .1;
    let bare = rig.enter_route("srv-a", query).await;
    assert_eq!(bare.status, 303);
    assert_eq!(bare.header("location").as_deref(), Some("/"));
}

#[tokio::test]
async fn hex_gs_is_a_host_only_http_only_strict_cookie_of_12_hours() {
    let (rig, who) = two_sessions().await;
    let url = rig.ticket_url(&who, "srv-a", "/").await;
    let reply = rig.follow(&url).await;
    let line = reply.cookie_line("hex_gs").expect("a hex_gs cookie");
    let value = reply.cookie("hex_gs").expect("its value");
    assert_eq!(value.len(), 64, "256 bits as hex");
    assert!(value.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let attributes: Vec<&str> = line.split(';').skip(1).map(str::trim).collect();
    for wanted in ["Path=/", "HttpOnly", "SameSite=Strict", "Max-Age=43200"] {
        assert!(attributes.contains(&wanted), "{wanted} in {line}");
    }
    assert!(
        !attributes
            .iter()
            .any(|a| a.starts_with("Domain") || *a == "Secure"),
        "host-only, and no Secure on http: {line}"
    );
    assert_ne!(
        rig.gs_cookie(&rig.ticket_url(&who, "srv-a", "/").await)
            .await,
        value,
        "every cookie is new"
    );
}

#[tokio::test]
async fn the_grant_names_its_pairing_and_its_session_and_lasts_12_hours() {
    let (rig, who) = two_sessions().await;
    let value = rig
        .gs_cookie(&rig.ticket_url(&who, "srv-a", "/").await)
        .await;
    let grant = rig.overview.grant("srv-a", &value).expect("a grant");
    assert_eq!(grant.pairing, who.id);
    assert!(
        rig.overview.grant("srv-b", &value).is_none(),
        "one session only"
    );
    assert!(rig.overview.grant("srv-a", &"0".repeat(64)).is_none());
    assert!(rig.overview.grant("srv-a", "").is_none());

    rig.clock.advance(Duration::from_secs(43_199));
    assert!(rig.overview.grant("srv-a", &value).is_some());
    rig.clock.advance(Duration::from_secs(1));
    assert!(
        rig.overview.grant("srv-a", &value).is_none(),
        "gone at 12 h"
    );
}

#[tokio::test]
async fn hex_gs_dies_with_its_pairing() {
    let (rig, first) = two_sessions().await;
    let second = rig.pair_in().await;
    let mut cookies = Vec::new();
    for who in [&first, &second] {
        for server in ["srv-a", "srv-b"] {
            let url = rig.ticket_url(who, server, "/").await;
            cookies.push((who.id.clone(), server, rig.gs_cookie(&url).await));
        }
    }
    for (owner, server, value) in &cookies {
        assert!(
            rig.overview.grant(server, value).is_some(),
            "{owner} on {server}"
        );
    }

    assert_eq!(
        rig.pairing
            .unpair(std::slice::from_ref(&first.id))
            .expect("unpaired"),
        1
    );
    for (owner, server, value) in &cookies {
        assert_eq!(
            rig.overview.grant(server, value).is_some(),
            *owner == second.id,
            "after unpairing the first: {owner} on {server}"
        );
    }

    assert_eq!(rig.pairing.unpair_all().expect("unpaired"), 1);
    for (_, server, value) in &cookies {
        assert!(rig.overview.grant(server, value).is_none());
    }
}

#[tokio::test]
async fn an_unpaired_browser_cannot_enter_with_its_old_cookie() {
    let (rig, who) = two_sessions().await;
    rig.pairing
        .unpair(std::slice::from_ref(&who.id))
        .expect("unpaired");
    let reply = rig.get("/api/v1/sessions", Some(&who.cookie)).await;
    assert_eq!(reply.status, 401);
}

// ------------------------------------------------------------------ stream

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_stream_sends_the_list_and_then_each_change_once() {
    let mut rig = Rig::listening().await;
    rig.add_session("srv-a", "/work/a", &[("one_way", "First")])
        .await;
    rig.add_session("srv-b", "/work/b", &[("two_way", "Other")])
        .await;
    rig.poll().await;
    let who = rig.pair_in().await;
    let listed = rig.get("/api/v1/sessions", Some(&who.cookie)).await.json();

    let mut socket = Socket::open(rig.port, Some(&who.cookie), None).expect("an upgrade");
    let hello = socket.read_json();
    assert_eq!(hello["schema_version"], json!(1));
    assert_eq!(hello["type"], json!("sessions"));
    assert_eq!(
        hello["sessions"], listed["sessions"],
        "the stream carries the API's list"
    );

    rig.script("srv-a", "/work/a", &[("one_way", "Second")]);
    rig.poll().await;
    rig.overview.changed();
    let second = socket.read_json();
    assert_eq!(
        second["sessions"][0]["decisions"][0]["title"],
        json!("Second")
    );
    assert_eq!(
        second["sessions"],
        rig.get("/api/v1/sessions", Some(&who.cookie)).await.json()["sessions"]
    );

    // Nothing changed: no frame follows, so the next frame is the next change.
    rig.overview.changed();
    rig.overview.changed();
    rig.script("srv-a", "/work/a", &[("one_way", "Third")]);
    rig.poll().await;
    rig.overview.changed();
    let third = socket.read_json();
    assert_eq!(
        third["sessions"][0]["decisions"][0]["title"],
        json!("Third")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_stream_refuses_a_browser_that_is_not_paired_or_not_same_origin() {
    let rig = Rig::listening().await;
    let who = rig.pair_in().await;
    assert_eq!(Socket::open(rig.port, None, None).err(), Some(401));
    assert_eq!(
        Socket::open(rig.port, Some(&"0".repeat(64)), None).err(),
        Some(401)
    );
    assert_eq!(
        Socket::open(rig.port, Some(&who.cookie), Some("http://evil.example")).err(),
        Some(403)
    );
    assert!(Socket::open(rig.port, Some(&who.cookie), None).is_ok());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unpairing_closes_the_overview_stream_with_4103() {
    let rig = Rig::listening().await;
    let first = rig.pair_in().await;
    let second = rig.pair_in().await;
    let mut closed = Socket::open(rig.port, Some(&first.cookie), None).expect("an upgrade");
    let mut kept = Socket::open(rig.port, Some(&second.cookie), None).expect("an upgrade");
    closed.read_json();
    kept.read_json();

    rig.pairing
        .unpair(std::slice::from_ref(&first.id))
        .expect("unpaired");
    assert_eq!(closed.read_close(), Some(4103));

    rig.pairing.unpair_all().expect("unpaired");
    assert_eq!(kept.read_close(), Some(4103));
}
