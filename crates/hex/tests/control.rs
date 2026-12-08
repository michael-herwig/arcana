//! The control side of the daemon: the loopback listener's checks and routes,
//! the registry's rules, the identity challenge that runs before any secret
//! leaves, the summaries polled from the sessions, and `SessionClient`, the
//! daemon's one client to a session server's `/gate/v1`.
//!
//! Sessions are the kit's `FakeSession`, answering the challenge with a
//! secret of the test's choosing. Secrets and the control token are derived
//! at run time. The router is driven in process except where a test needs
//! the real listener.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::Query;
use axum::http::{HeaderMap, HeaderValue, Request};
use axum::routing::get;
use axum::{Json, Router};
use ed25519_dalek::{Signature, VerifyingKey};
use hex::gate::envelope;
use hex::gate::proto::{self, Api, Client, HelloBody, RegisterRequest};
use hex::gate_daemon::control::{
    self, ClientError, Clock, CloseCode, CloseFrame, Control, Message, REGISTRATION_TTL,
    SessionClient, SessionTable,
};
use hex::gate_daemon::sign::NoSigner;
use hex::gate_daemon::state::{GateState, HostMode, Registry, StaticConfig};
use hex_testkit::gate::{
    FakeSession, Forger, Reply, SessionSpec, TYPE_HELLO, now_secs, pae, sha256_hex,
};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::{JoinHandle, JoinSet};

#[path = "gate_common/mod.rs"]
mod common;

#[cfg(test)]
mod support {
    use super::*;
    use crate::common::state_fakes::{Fakes, fakes};
    use axum::extract::ws::{Message as WsMessage, WebSocket, WebSocketUpgrade};
    use base64::Engine as _;
    use base64::prelude::BASE64_URL_SAFE_NO_PAD as B64;
    use hex::gate::proto::AuditHead;
    use hex::gate_daemon::control::{KeyAdmin, KeyError, KeyReset, TrustStatus};
    use hex::gate_daemon::pair::{
        NoRevoke, Opener, Os, Pairing, Platform, Settings, SystemWallClock,
    };
    use hex_testkit::gate::GateEnv;
    use http_body_util::BodyExt;
    use p256::ecdsa::SigningKey;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    use tower::ServiceExt;

    pub(crate) const CONTROL_PORT: u16 = 41_731;

    /// A secret that differs per label and per run-independent seed.
    pub(crate) fn secret(label: &str) -> String {
        sha256_hex(format!("hex-gate.control.test\0{label}").as_bytes())
    }

    /// A clock the test moves by hand.
    pub(crate) struct ManualClock {
        base: Instant,
        offset: Mutex<Duration>,
    }

    impl ManualClock {
        pub(crate) fn new() -> Self {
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

    pub(crate) struct Out {
        pub(crate) status: u16,
        pub(crate) body: Vec<u8>,
    }

    impl Out {
        pub(crate) fn json(&self) -> Value {
            serde_json::from_slice(&self.body).unwrap_or(Value::Null)
        }

        pub(crate) fn error(&self) -> String {
            self.json()["error"].as_str().unwrap_or_default().to_owned()
        }
    }

    pub(crate) struct Harness {
        pub(crate) router: Router,
        pub(crate) table: Arc<SessionTable>,
        pub(crate) clock: Arc<ManualClock>,
        pub(crate) fakes: Fakes,
        pub(crate) token: String,
        pub(crate) port: u16,
    }

    impl Harness {
        pub(crate) fn new() -> Self {
            Self::build(CONTROL_PORT, StaticConfig::default(), |_| {})
        }

        pub(crate) fn build(
            port: u16,
            config: StaticConfig,
            edit: impl FnOnce(&mut GateState),
        ) -> Self {
            Self::wired(port, config, edit, |_, control| control)
        }

        /// `build`, with the control handed the handles `wire` adds.
        pub(crate) fn wired(
            port: u16,
            config: StaticConfig,
            edit: impl FnOnce(&mut GateState),
            wire: impl FnOnce(&GateState, Control) -> Control,
        ) -> Self {
            let clock = Arc::new(ManualClock::new());
            let table = Arc::new(SessionTable::new(clock.clone()));
            let (base, fakes) = fakes(config);
            let mut state = (*base).clone();
            state.registry = table.clone();
            edit(&mut state);
            let token = secret("control-token");
            let control = Control::new(Arc::new(state.clone()), Arc::clone(&table), &token, port);
            let control = wire(&state, control);
            Self {
                router: control.router(),
                table,
                clock,
                fakes,
                token,
                port,
            }
        }

        pub(crate) fn host(&self) -> String {
            format!("127.0.0.1:{}", self.port)
        }

        pub(crate) fn bearer(&self) -> String {
            format!("Bearer {}", self.token)
        }

        /// Sends exactly the headers given: no `Host`, no credential.
        pub(crate) async fn send(
            &self,
            method: &str,
            uri: &str,
            headers: &[(&str, &str)],
            body: &[u8],
        ) -> Out {
            let mut builder = Request::builder().method(method).uri(uri);
            for (name, value) in headers {
                builder = builder.header(*name, *value);
            }
            let request = builder.body(Body::from(body.to_vec())).expect("request");
            let Ok(response) = self.router.clone().oneshot(request).await;
            let status = response.status().as_u16();
            let body = response
                .into_body()
                .collect()
                .await
                .expect("body")
                .to_bytes()
                .to_vec();
            Out { status, body }
        }

        /// A well-formed call: the exact `Host` and the control token.
        pub(crate) async fn call(&self, method: &str, uri: &str, body: &[u8]) -> Out {
            let (host, bearer) = (self.host(), self.bearer());
            self.send(
                method,
                uri,
                &[
                    ("host", &host),
                    ("authorization", &bearer),
                    ("content-type", "application/json"),
                ],
                body,
            )
            .await
        }

        pub(crate) async fn register(&self, request: &RegisterRequest) -> Out {
            let body = serde_json::to_vec(request).expect("register body");
            self.call("POST", "/control/v1/register", &body).await
        }

        pub(crate) async fn heartbeat(&self, server_id: &str) -> Out {
            let body = json!({"server_id": server_id}).to_string();
            self.call("POST", "/control/v1/heartbeat", body.as_bytes())
                .await
        }

        pub(crate) async fn unregister(&self, server_id: &str) -> Out {
            let body = json!({"server_id": server_id}).to_string();
            self.call("POST", "/control/v1/unregister", body.as_bytes())
                .await
        }

        pub(crate) async fn status(&self) -> Value {
            let out = self.call("GET", "/control/v1/status", b"").await;
            assert_eq!(out.status, 200, "status");
            out.json()
        }

        /// Every audit line written so far, parsed.
        pub(crate) fn audit_lines(&self) -> Vec<Value> {
            let chain = self
                .fakes
                .audit
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            (1..=chain.len() as u64)
                .filter_map(|seq| chain.line(seq))
                .map(|line| serde_json::from_slice(line).expect("audit line"))
                .collect()
        }

        /// The kit's own registry and pairings are never what the control side writes.
        pub(crate) fn untouched(&self) {
            assert_eq!(self.fakes.registry.server_ids().len(), 0);
            assert!(!self.fakes.pairings.paired());
        }
    }

    pub(crate) fn request(
        server_id: &str,
        epoch: &str,
        port: u16,
        session_id: Option<&str>,
        gate_secret: &str,
    ) -> RegisterRequest {
        RegisterRequest {
            server_id: server_id.to_owned(),
            epoch: epoch.to_owned(),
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
                gate: 1,
            },
            version: "0.1.0".to_owned(),
            pid: 4242,
            gate_secret: gate_secret.to_owned(),
        }
    }

    pub(crate) fn session(server_id: &str, epoch: &str, secret: &str) -> FakeSession {
        FakeSession::start(SessionSpec::new(server_id, epoch, secret)).expect("fake session")
    }

    /// A summary body as a session server answers `GET /gate/v1/summary`.
    pub(crate) fn summary(server_id: &str, classes: &[&str]) -> Value {
        let decisions: Vec<Value> = classes
            .iter()
            .enumerate()
            .map(|(index, class)| {
                json!({
                    "id": format!("d{index}"),
                    "class": class,
                    "title": "Pick one",
                    "created": "2026-12-06T08:00:00Z",
                })
            })
            .collect();
        json!({
            "schema_version": 1,
            "server_id": server_id,
            "session_id": "sess",
            "worktree": "/work/tree",
            "client": {"name": "claude", "version": "1"},
            "state": "idle",
            "read_only": false,
            "decisions": decisions,
            "inbox": {"pending": 0},
            "total": classes.len(),
            "truncated": false,
        })
    }

    pub(crate) fn script_summary(session: &FakeSession, body: &Value) {
        session.script("GET", "/gate/v1/summary", Reply::json(200, body));
    }

    /// Checks the envelope's signature over its PAE with the forger's public
    /// key, independent of the library's verifier, and parses the body.
    pub(crate) fn verified_hello(forger: &Forger, bytes: &[u8]) -> HelloBody {
        let wrapper = envelope::parse(bytes).expect("an envelope");
        assert_eq!(wrapper.payload_type, TYPE_HELLO);
        assert_eq!(wrapper.keyid, forger.kid());
        let key = VerifyingKey::from_bytes(&forger.public_bytes()).expect("public key");
        let signature = Signature::from_slice(&wrapper.sig).expect("signature");
        key.verify_strict(&pae(TYPE_HELLO, &wrapper.payload), &signature)
            .expect("hello is signed by the daemon's key");
        proto::from_slice(&wrapper.payload).expect("hello body")
    }

    /// Forwards every connection to `target`: what a hostile listener does
    /// to borrow another listener's answers.
    pub(crate) struct Forwarder {
        pub(crate) port: u16,
        task: JoinHandle<()>,
    }

    impl Forwarder {
        pub(crate) async fn to(target: u16) -> Self {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .await
                .expect("bind");
            let port = listener.local_addr().expect("addr").port();
            let task = tokio::spawn(async move {
                // Dropping the set at abort ends every open connection.
                let mut connections = JoinSet::new();
                while let Ok((mut inbound, _)) = listener.accept().await {
                    connections.spawn(async move {
                        if let Ok(mut outbound) =
                            TcpStream::connect((Ipv4Addr::LOCALHOST, target)).await
                        {
                            tokio::io::copy_bidirectional(&mut inbound, &mut outbound)
                                .await
                                .ok();
                        }
                    });
                }
            });
            Self { port, task }
        }

        pub(crate) async fn stop(self) {
            self.task.abort();
            assert!(self.task.await.expect_err("aborted").is_cancelled());
        }
    }

    /// A session server that proves its identity and never answers anything else.
    pub(crate) struct Stall {
        pub(crate) port: u16,
        task: JoinHandle<()>,
    }

    impl Stall {
        pub(crate) async fn start(server_id: &str, epoch: &str, secret: &str) -> Self {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .await
                .expect("bind");
            let port = listener.local_addr().expect("addr").port();
            let (server_id, epoch, secret) =
                (server_id.to_owned(), epoch.to_owned(), secret.to_owned());
            let identity = move |Query(query): Query<HashMap<String, String>>| async move {
                let challenge = query.get("challenge").map_or("", String::as_str);
                let proof =
                    FakeSession::identity_proof(&secret, challenge, &server_id, &epoch, port);
                Json(json!({
                    "schema_version": 1,
                    "server_id": server_id,
                    "epoch": epoch,
                    "api": {"ws": 1, "hook": 1, "gate": 1},
                    "proof": proof,
                }))
            };
            let app = Router::new()
                .route("/gate/v1/identity", get(identity))
                .fallback(std::future::pending::<&'static str>);
            let task = tokio::spawn(async move {
                // The server ends only when the test aborts it.
                axum::serve(listener, app).await.ok();
            });
            Self { port, task }
        }

        pub(crate) async fn stop(self) {
            self.task.abort();
            assert!(self.task.await.expect_err("aborted").is_cancelled());
        }
    }

    /// What an `Upstream` saw: which route, with which request headers.
    pub(crate) type Seen = Arc<Mutex<Vec<(&'static str, HeaderMap)>>>;

    /// A session server with a real `/gate/v1`: it answers the identity
    /// challenge and upgrades `/gate/v1/c/ws/v1` on the subprotocol
    /// `hex.console.v1`, sends `hello`, then echoes every frame.
    pub(crate) struct Upstream {
        pub(crate) port: u16,
        pub(crate) seen: Seen,
        task: JoinHandle<()>,
    }

    impl Upstream {
        pub(crate) async fn start(server_id: &str, epoch: &str, secret: &str) -> Self {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .await
                .expect("bind");
            let port = listener.local_addr().expect("addr").port();
            let seen = Seen::default();
            let (server_id, epoch, secret) =
                (server_id.to_owned(), epoch.to_owned(), secret.to_owned());
            let identity = {
                let seen = Arc::clone(&seen);
                move |headers: HeaderMap, Query(query): Query<HashMap<String, String>>| async move {
                    seen.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(("identity", headers));
                    let challenge = query.get("challenge").map_or("", String::as_str);
                    let proof =
                        FakeSession::identity_proof(&secret, challenge, &server_id, &epoch, port);
                    Json(json!({
                        "schema_version": 1,
                        "server_id": server_id,
                        "epoch": epoch,
                        "api": {"ws": 1, "hook": 1, "gate": 1},
                        "proof": proof,
                    }))
                }
            };
            let socket = {
                let seen = Arc::clone(&seen);
                move |headers: HeaderMap, upgrade: WebSocketUpgrade| async move {
                    seen.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(("ws", headers));
                    upgrade.protocols(["hex.console.v1"]).on_upgrade(echo)
                }
            };
            let app = Router::new()
                .route("/gate/v1/identity", get(identity))
                .route("/gate/v1/c/ws/v1", get(socket));
            let task = tokio::spawn(async move {
                // The server ends only when the test aborts it.
                axum::serve(listener, app).await.ok();
            });
            Self { port, seen, task }
        }

        /// The routes hit, in order.
        pub(crate) fn routes(&self) -> Vec<&'static str> {
            let seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
            seen.iter().map(|(route, _)| *route).collect()
        }

        /// The headers of the `index`th request.
        pub(crate) fn headers(&self, index: usize) -> HeaderMap {
            let seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
            seen[index].1.clone()
        }

        pub(crate) async fn stop(self) {
            self.task.abort();
            assert!(self.task.await.expect_err("aborted").is_cancelled());
        }
    }

    /// An opener that records the pages it was handed and can be made to fail.
    #[derive(Default)]
    pub(crate) struct Recorder {
        pub(crate) opened: Mutex<Vec<PathBuf>>,
        pub(crate) fail: AtomicBool,
    }

    impl Opener for Recorder {
        fn open(&self, file: &Path) -> io::Result<()> {
            self.opened
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(file.to_owned());
            if self.fail.load(Ordering::SeqCst) {
                Err(io::Error::other("no browser"))
            } else {
                Ok(())
            }
        }
    }

    /// Key handle over memory: a reset moves to a new kid and the next seq.
    pub(crate) struct MemoryKeys {
        state: Mutex<(String, u64)>,
        pub(crate) resets: AtomicUsize,
    }

    impl MemoryKeys {
        pub(crate) fn new(kid: &str) -> Self {
            Self {
                state: Mutex::new((kid.to_owned(), 4)),
                resets: AtomicUsize::new(0),
            }
        }

        pub(crate) fn kid(&self) -> String {
            self.state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .0
                .clone()
        }
    }

    impl KeyAdmin for MemoryKeys {
        fn reset(&self, confirm: &str) -> Result<KeyReset, KeyError> {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            if state.0 != confirm {
                return Err(KeyError::Confirm);
            }
            self.resets.fetch_add(1, Ordering::SeqCst);
            let old_kid = state.0.clone();
            state.0 = sha256_hex(old_kid.as_bytes()).chars().take(32).collect();
            state.1 += 1;
            Ok(KeyReset {
                old_kid,
                kid: state.0.clone(),
                trust_seq: state.1,
            })
        }

        fn status(&self) -> TrustStatus {
            let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            TrustStatus {
                trust_seq: Some(state.1),
                pin_kid: Some(state.0.clone()),
                audit: Some(AuditHead {
                    seq: 7,
                    head: sha256_hex(b"audit head"),
                }),
            }
        }
    }

    pub(crate) fn linux() -> Platform {
        Platform {
            os: Os::Linux,
            display: true,
            wsl: false,
            ssh: false,
            macos_major: None,
        }
    }

    pub(crate) fn ssh() -> Platform {
        Platform {
            display: false,
            ssh: true,
            ..linux()
        }
    }

    pub(crate) const BROWSER_HOST: &str = "hex-gate.localhost:7741";

    /// A control listener with the pairing module and a key handle behind it.
    pub(crate) struct Rig {
        pub(crate) h: Harness,
        pub(crate) pairing: Arc<Pairing>,
        pub(crate) opener: Arc<Recorder>,
        pub(crate) keys: Arc<MemoryKeys>,
        /// How many times the drain hook ran.
        pub(crate) drained: Arc<AtomicUsize>,
        _env: GateEnv,
    }

    impl Rig {
        pub(crate) fn new(platform: Platform) -> Self {
            Self::seeded(platform, &[], Duration::from_millis(200))
        }

        /// `ids` are pairings already on disk when the module starts;
        /// `hold` is how long `pair/pending` waits.
        pub(crate) fn seeded(platform: Platform, ids: &[&str], hold: Duration) -> Self {
            let env = GateEnv::new().expect("env");
            write_pairings(&env, ids);
            let opener = Arc::new(Recorder::default());
            let kid: String = secret("kid").chars().take(32).collect();
            let keys = Arc::new(MemoryKeys::new(&kid));
            let config = StaticConfig {
                allowed_hosts: vec!["forward.example:9000".to_owned()],
                ..StaticConfig::default()
            };
            let (settings_opener, settings_env) = (opener.clone(), &env);
            let drained = Arc::new(AtomicUsize::new(0));
            let hook_count = Arc::clone(&drained);
            let mut built = None;
            let h = Harness::wired(
                CONTROL_PORT,
                config,
                |_| {},
                |state, control| {
                    let pairing = Pairing::new(
                        Settings {
                            state_dir: settings_env.state_dir(),
                            run_dir: settings_env.run_dir(),
                            platform,
                            opener: settings_opener,
                            clock: Arc::new(SystemWallClock),
                            revoke: Arc::new(NoRevoke),
                        },
                        state,
                    )
                    .expect("pairing");
                    built = Some(Arc::clone(&pairing));
                    control
                        .with_pairing(pairing)
                        .with_keys(keys.clone())
                        .with_drain(Arc::new(move || {
                            hook_count.fetch_add(1, Ordering::SeqCst);
                        }))
                        .with_pending_hold(hold)
                },
            );
            Self {
                h,
                pairing: built.expect("the wiring ran"),
                opener,
                keys,
                drained,
                _env: env,
            }
        }

        pub(crate) async fn post(&self, path: &str, body: &Value) -> Out {
            self.h.call("POST", path, body.to_string().as_bytes()).await
        }

        /// What a browser does with a manual code: types it at the gate.
        pub(crate) async fn type_code(&self, code: &str, user_agent: &str) -> Value {
            let request = Request::builder()
                .method("POST")
                .uri("/pair")
                .header("host", BROWSER_HOST)
                .header("user-agent", user_agent)
                .header("content-type", "application/json")
                .header("accept", "application/json")
                .body(Body::from(json!({"code": code}).to_string()))
                .expect("request");
            let Ok(response) = self.pairing.router().oneshot(request).await;
            assert_eq!(response.status().as_u16(), 202, "the code is taken");
            let body = response.into_body().collect().await.expect("body");
            serde_json::from_slice(&body.to_bytes()).expect("json")
        }
    }

    /// Writes `pairings.json` with one entry per id, each with a device key
    /// made now.
    fn write_pairings(env: &GateEnv, ids: &[&str]) {
        if ids.is_empty() {
            return;
        }
        let rows: Vec<Value> = ids
            .iter()
            .enumerate()
            .map(|(index, id)| {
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
                    "created": format!("2026-12-0{}T08:00:00Z", index + 1),
                    "last_seen": format!("2026-12-0{}T09:30:00Z", index + 1),
                    "cookie_sha256": sha256_hex(id.as_bytes()),
                    "device_jwk": {
                        "kty": "EC",
                        "crv": "P-256",
                        "x": B64.encode(&bytes[1..33]),
                        "y": B64.encode(&bytes[33..65]),
                    },
                    "ua": "Test/1.0",
                })
            })
            .collect();
        let table = json!({"schema_version": 1, "pairings": rows});
        hex::paths::write_private(
            &env.state_dir().join("pairings.json"),
            table.to_string().as_bytes(),
        )
        .expect("pairings file");
    }

    async fn echo(mut socket: WebSocket) {
        if socket.send(WsMessage::Text("hello".into())).await.is_err() {
            return;
        }
        while let Some(Ok(frame)) = socket.recv().await {
            if matches!(frame, WsMessage::Close(_)) || socket.send(frame).await.is_err() {
                break;
            }
        }
    }
}

use support::{
    CONTROL_PORT, Forwarder, Harness, Rig, Stall, Upstream, linux, request, script_summary, secret,
    session, ssh, summary, verified_hello,
};

const NONCE: &str = "0123456789abcdef0123456789abcdef";

fn is_hex32(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

// ---------------------------------------------------------------------------
// The token and the listener's checks
// ---------------------------------------------------------------------------

#[test]
fn token_comparison_is_exact() {
    let token = secret("control-token");
    assert!(control::token_matches(&token, &token));
    let mut last_changed = token.clone();
    last_changed.pop();
    last_changed.push('z');
    let mut shorter = token.clone();
    shorter.pop();
    for given in [
        "",
        last_changed.as_str(),
        shorter.as_str(),
        &format!("{token}0"),
        &token.to_uppercase(),
    ] {
        assert!(!control::token_matches(&token, given), "{given:?}");
    }
    assert!(
        !control::token_matches("", ""),
        "an empty token matches nothing"
    );
}

/// The token is compared through `subtle`, never with `==`: a comparison that
/// returns at the first differing byte tells a local process which prefix of
/// the token it guessed.
#[test]
fn token_is_compared_with_subtle() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/gate_daemon/control");
    let mut source = String::new();
    for entry in std::fs::read_dir(dir).expect("src/control") {
        let path = entry.expect("entry").path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            source.push_str(&std::fs::read_to_string(path).expect("source"));
        }
    }
    assert!(
        source.contains("ct_eq"),
        "the token comparison uses subtle's ct_eq"
    );
}

#[tokio::test]
async fn routes_other_than_hello_need_the_bearer_token() {
    let h = Harness::new();
    let token = h.token.clone();
    let mut wrong_last = token.clone();
    wrong_last.pop();
    wrong_last.push('z');
    let mut short = token.clone();
    short.pop();
    let variants: Vec<Option<String>> = vec![
        None,
        Some(String::new()),
        Some("Bearer".to_owned()),
        Some("Bearer ".to_owned()),
        Some("Bearer wrong".to_owned()),
        Some(format!("Bearer {wrong_last}")),
        Some(format!("Bearer {token}0")),
        Some(format!("Bearer {short}")),
        Some(token.clone()),
        Some(format!("Basic {token}")),
    ];
    let host = h.host();
    for (method, path) in [
        ("GET", "/control/v1/status"),
        ("POST", "/control/v1/register"),
        ("POST", "/control/v1/heartbeat"),
        ("POST", "/control/v1/unregister"),
    ] {
        for variant in &variants {
            let mut headers = vec![("host", host.as_str())];
            if let Some(value) = variant {
                headers.push(("authorization", value.as_str()));
            }
            let out = h.send(method, path, &headers, b"{}").await;
            assert_eq!(out.status, 401, "{method} {path} {variant:?}");
            assert_eq!(out.error(), "unauthorized");
        }
    }
    // With the token the same routes get past the credential and read the body.
    let out = h.call("POST", "/control/v1/register", b"{}").await;
    assert_eq!(out.status, 400);
    h.untouched();
}

/// A request that carries `Origin` came from a browser page, which must never
/// reach the control routes, with or without the token.
#[tokio::test]
async fn origin_header_is_refused_on_every_route() {
    let h = Harness::new();
    let (host, bearer) = (h.host(), h.bearer());
    let routes = [
        ("GET", format!("/control/v1/hello?nonce={NONCE}")),
        ("GET", "/control/v1/status".to_owned()),
        ("POST", "/control/v1/register".to_owned()),
        ("POST", "/control/v1/heartbeat".to_owned()),
        ("POST", "/control/v1/unregister".to_owned()),
    ];
    for (method, uri) in &routes {
        for origin in [
            format!("http://{host}"),
            "http://evil.example".to_owned(),
            "null".to_owned(),
            String::new(),
        ] {
            let out = h
                .send(
                    method,
                    uri,
                    &[
                        ("host", &host),
                        ("authorization", &bearer),
                        ("origin", &origin),
                    ],
                    b"{}",
                )
                .await;
            assert_eq!(out.status, 403, "{method} {uri} Origin {origin:?}");
        }
    }
}

#[tokio::test]
async fn host_must_be_the_exact_loopback_authority() {
    let h = Harness::new();
    let bearer = h.bearer();
    let wrong_hosts = [
        format!("localhost:{CONTROL_PORT}"),
        format!("127.0.0.1:{}", CONTROL_PORT + 1),
        "127.0.0.1".to_owned(),
        format!("hex-gate.localhost:{CONTROL_PORT}"),
        format!("127.0.0.1.evil.example:{CONTROL_PORT}"),
        format!("[::1]:{CONTROL_PORT}"),
        format!("127.0.0.1:{CONTROL_PORT}:1"),
    ];
    let hello = format!("/control/v1/hello?nonce={NONCE}");
    for host in &wrong_hosts {
        for uri in [hello.as_str(), "/control/v1/status"] {
            let out = h
                .send(
                    "GET",
                    uri,
                    &[("host", host), ("authorization", &bearer)],
                    b"",
                )
                .await;
            assert_eq!(out.status, 403, "{uri} Host {host:?}");
        }
    }
    for uri in [hello.as_str(), "/control/v1/status"] {
        let out = h.send("GET", uri, &[("authorization", &bearer)], b"").await;
        assert_eq!(out.status, 403, "{uri} without Host");
    }
}

/// The `Host` check comes before the credential: a rebinding page that
/// guessed nothing learns nothing about the token.
#[tokio::test]
async fn host_is_checked_before_the_token() {
    let h = Harness::new();
    let out = h
        .send(
            "GET",
            "/control/v1/status",
            &[("host", "evil.example")],
            b"",
        )
        .await;
    assert_eq!(out.status, 403);
}

#[tokio::test]
async fn methods_and_paths_are_fixed() {
    let h = Harness::new();
    let host = h.host();
    let hello = format!("/control/v1/hello?nonce={NONCE}");
    assert_eq!(
        h.send("POST", &hello, &[("host", &host)], b"{}")
            .await
            .status,
        405
    );
    assert_eq!(h.call("GET", "/control/v1/register", b"").await.status, 405);
    assert_eq!(h.call("GET", "/control/v1/nowhere", b"").await.status, 404);
}

// ---------------------------------------------------------------------------
// hello
// ---------------------------------------------------------------------------

#[tokio::test]
async fn hello_is_signed_with_the_nonce_and_needs_no_token() {
    let h = Harness::new();
    let host = h.host();
    let out = h
        .send(
            "GET",
            &format!("/control/v1/hello?nonce={NONCE}"),
            &[("host", &host)],
            b"",
        )
        .await;
    assert_eq!(out.status, 200);
    let hello = verified_hello(&h.fakes.forger, &out.body);
    assert_eq!(hello.v, 1);
    assert_eq!(hello.kid, h.fakes.forger.kid());
    assert_eq!(hello.nonce, NONCE);
    assert_eq!(hello.control_port, CONTROL_PORT);
    assert_eq!(hello.origin, "http://hex-gate.localhost:7741");
    assert_eq!(hello.pid, std::process::id());
    assert_eq!(hello.version, env!("CARGO_PKG_VERSION"));
    assert!(
        hello.iat.abs_diff(now_secs()) <= 5,
        "iat is the current time"
    );

    let other = "fedcba9876543210fedcba9876543210";
    let second = h
        .send(
            "GET",
            &format!("/control/v1/hello?nonce={other}"),
            &[("host", &host)],
            b"",
        )
        .await;
    assert_eq!(verified_hello(&h.fakes.forger, &second.body).nonce, other);
}

#[tokio::test]
async fn hello_names_the_origin_of_the_host_mode_and_port() {
    for (host_mode, port, origin) in [
        (HostMode::Auto, 8123, "http://hex-gate.localhost:8123"),
        (HostMode::Localhost, 7741, "http://localhost:7741"),
    ] {
        let config = StaticConfig {
            port,
            host_mode,
            allowed_hosts: Vec::new(),
        };
        let h = Harness::build(CONTROL_PORT, config, |_| {});
        let host = h.host();
        let out = h
            .send(
                "GET",
                &format!("/control/v1/hello?nonce={NONCE}"),
                &[("host", &host)],
                b"",
            )
            .await;
        assert_eq!(verified_hello(&h.fakes.forger, &out.body).origin, origin);
    }
}

#[tokio::test]
async fn hello_refuses_a_nonce_that_is_not_32_hex() {
    let h = Harness::new();
    let host = h.host();
    let short: String = NONCE.chars().take(31).collect();
    for query in [
        String::new(),
        "?nonce=".to_owned(),
        "?nonce=abc".to_owned(),
        format!("?nonce={short}"),
        format!("?nonce={NONCE}0"),
        format!("?nonce={}", "g".repeat(32)),
        format!("?nonce={short}%20"),
    ] {
        let out = h
            .send(
                "GET",
                &format!("/control/v1/hello{query}"),
                &[("host", &host)],
                b"",
            )
            .await;
        assert_eq!(out.status, 400, "{query:?}");
    }
}

/// With no key the daemon signs nothing, `hello` included: it answers
/// `unavailable` rather than an unsigned or foreign-signed body.
#[tokio::test]
async fn hello_without_a_key_is_unavailable() {
    let h = Harness::build(CONTROL_PORT, StaticConfig::default(), |state| {
        state.signer = Arc::new(NoSigner);
    });
    let host = h.host();
    let out = h
        .send(
            "GET",
            &format!("/control/v1/hello?nonce={NONCE}"),
            &[("host", &host)],
            b"",
        )
        .await;
    assert_eq!(out.status, 503);
    assert_eq!(out.error(), "unavailable");
}

// ---------------------------------------------------------------------------
// Registration
// ---------------------------------------------------------------------------

#[tokio::test]
async fn register_runs_the_identity_challenge_before_any_secret() {
    let h = Harness::new();
    let secret = secret("session-a");
    let first = session("s1", "e1", &secret);
    let out = h
        .register(&request("s1", "e1", first.port(), Some("sess"), &secret))
        .await;
    assert_eq!(out.status, 200);
    assert_eq!(out.json()["schema_version"], 1);
    let entry = h.table.session("s1").expect("registered");
    assert_eq!((entry.server_id.as_str(), entry.port), ("s1", first.port()));

    let seen = first.requests();
    let identity = seen.first().expect("the daemon contacted the session");
    assert_eq!(
        (identity.method.as_str(), identity.path.as_str()),
        ("GET", "/gate/v1/identity")
    );
    assert!(is_hex32(
        identity.query_param("challenge").expect("a challenge")
    ));
    for request in &seen {
        assert!(
            !request.query.contains(&secret)
                && !String::from_utf8_lossy(&request.body).contains(&secret)
        );
        if request.path == "/gate/v1/identity" {
            assert!(
                request.header("authorization").is_none(),
                "no credential with the challenge"
            );
        }
        assert_eq!(
            request.header("host"),
            Some(format!("127.0.0.1:{}", first.port()).as_str())
        );
    }

    // A second registration of the same session gets a fresh challenge.
    let again = h
        .register(&request("s1", "e1", first.port(), Some("sess"), &secret))
        .await;
    assert_eq!(again.status, 200);
    let challenges: Vec<_> = first
        .calls_to("/gate/v1/identity")
        .iter()
        .filter_map(|call| call.query_param("challenge").map(str::to_owned))
        .collect();
    assert_eq!(challenges.len(), 2);
    assert_ne!(challenges[0], challenges[1]);
}

/// The proof binds the port the daemon dialled: a listener that forwards to
/// another session's port relays a proof made for the other port.
#[tokio::test]
async fn register_refuses_a_proof_made_for_another_port() {
    let h = Harness::new();
    let secret = secret("session-a");
    let real = session("s1", "e1", &secret);
    let relay = Forwarder::to(real.port()).await;
    let out = h
        .register(&request("s1", "e1", relay.port, Some("sess"), &secret))
        .await;
    assert_eq!(out.status, 403);
    assert!(h.table.session("s1").is_none());
    assert!(!real.saw_bearer(&secret));
    relay.stop().await;
    h.untouched();
}

#[tokio::test]
async fn first_registration_wins() {
    let h = Harness::new();
    let (secret_a, secret_b) = (secret("session-a"), secret("session-b"));
    let first = session("s1", "e1", &secret_a);
    let second = session("s1", "e2", &secret_b);
    assert_eq!(
        h.register(&request("s1", "e1", first.port(), Some("sess"), &secret_a))
            .await
            .status,
        200
    );

    let out = h
        .register(&request("s1", "e2", second.port(), Some("sess"), &secret_b))
        .await;
    assert_eq!(out.status, 409);
    assert_eq!(out.error(), "conflict");
    assert!(second.requests().is_empty(), "the loser is never contacted");
    assert_eq!(h.table.session("s1").expect("kept").port, first.port());

    let refused: Vec<Value> = h
        .audit_lines()
        .into_iter()
        .filter(|line| line["event"] == "refused")
        .collect();
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0]["route"], "/control/v1/register");
    assert_eq!(refused[0]["reason"], "conflict");
    let line = refused[0].to_string();
    assert!(
        !line.contains(&secret_a) && !line.contains(&secret_b),
        "no secret in the log"
    );

    // The holder of the first secret registers again without a conflict.
    let same = h
        .register(&request("s1", "e1", first.port(), Some("sess"), &secret_a))
        .await;
    assert_eq!(same.status, 200);
}

/// A `server_id` is the host label of the session's origin: only characters a
/// DNS label can carry, none of which another case could change.
#[tokio::test]
async fn register_refuses_a_server_id_outside_the_dns_label_charset() {
    let h = Harness::new();
    let secret = secret("session-a");
    let probe = session("s1", "e1", &secret);
    let too_long = "a".repeat(64);
    for id in ["a_b", "a.b", "a b", "-ab", "ab-", "", "ab\u{e9}", &too_long] {
        let out = h
            .register(&request(id, "e1", probe.port(), Some("sess"), &secret))
            .await;
        assert_eq!(out.status, 400, "{id:?}");
    }
    assert_eq!(probe.requests().len(), 0, "no session is contacted");
    let fine = session("ab-1", "e1", &secret);
    let out = h
        .register(&request("ab-1", "e1", fine.port(), Some("sess"), &secret))
        .await;
    assert_eq!(out.status, 200);
}

/// Two ids that differ only in case are one origin label once the host is
/// lower-cased, so they must not both register, even under one secret.
#[tokio::test]
async fn register_refuses_an_id_equal_to_a_registered_one_in_upper_case() {
    let h = Harness::new();
    let secret = secret("session-a");
    let first = session("abc", "e1", &secret);
    let second = session("AbC", "e1", &secret);
    assert_eq!(
        h.register(&request("abc", "e1", first.port(), Some("sess"), &secret))
            .await
            .status,
        200
    );
    let out = h
        .register(&request("AbC", "e1", second.port(), Some("sess"), &secret))
        .await;
    assert_eq!(out.status, 409);
    assert_eq!(out.error(), "conflict");
    assert!(second.requests().is_empty(), "the loser is never contacted");
    assert!(h.table.session("AbC").is_none());
    assert_eq!(h.table.session("abc").expect("kept").port, first.port());
}

#[tokio::test]
async fn register_port_must_be_1024_or_above() {
    let h = Harness::new();
    let secret = secret("session-a");
    for port in [0, 1, 80, 1023] {
        let out = h
            .register(&request("s1", "e1", port, Some("sess"), &secret))
            .await;
        assert_eq!(out.status, 400, "port {port}");
    }
    assert!(h.table.session("s1").is_none());
    h.untouched();
}

#[tokio::test]
async fn register_refuses_malformed_bodies_without_contacting_a_session() {
    let h = Harness::new();
    let secret = secret("session-a");
    let probe = session("s1", "e1", &secret);
    let good = serde_json::to_string(&request("s1", "e1", probe.port(), Some("sess"), &secret))
        .expect("body");
    let unknown_field = good.replacen('{', "{\"extra\":1,", 1);
    let duplicate_port = good.replacen('{', &format!("{{\"port\":{},", probe.port()), 1);
    for body in [
        String::new(),
        "not json".to_owned(),
        "[]".to_owned(),
        unknown_field,
        duplicate_port,
    ] {
        let out = h
            .call("POST", "/control/v1/register", body.as_bytes())
            .await;
        assert_eq!(out.status, 400, "{body:?}");
    }
    for body in [
        r#"{"server_id":"s1","extra":1}"#,
        "{}",
        r#"{"server_id":"s1","server_id":"s2"}"#,
    ] {
        assert_eq!(
            h.call("POST", "/control/v1/heartbeat", body.as_bytes())
                .await
                .status,
            400
        );
        assert_eq!(
            h.call("POST", "/control/v1/unregister", body.as_bytes())
                .await
                .status,
            400
        );
    }
    assert_eq!(probe.requests().len(), 0, "no session is contacted");
    assert!(h.table.session("s1").is_none());
}

#[tokio::test]
async fn registration_expires_150_seconds_after_the_last_heartbeat() {
    assert_eq!(REGISTRATION_TTL, Duration::from_secs(150));
    let h = Harness::new();
    let secret = secret("session-a");
    let first = session("s1", "e1", &secret);
    h.register(&request("s1", "e1", first.port(), Some("sess"), &secret))
        .await;

    h.clock.advance(Duration::from_secs(149));
    assert!(h.table.session("s1").is_some());
    assert_eq!(h.heartbeat("s1").await.status, 200);
    h.clock.advance(Duration::from_secs(149));
    assert!(
        h.table.session("s1").is_some(),
        "a heartbeat restarts the 150 s"
    );
    h.clock.advance(Duration::from_secs(2));
    assert!(h.table.session("s1").is_none());
    assert!(h.table.state_of("s1").is_none());
    assert!(h.table.client("s1").is_none());
    assert_eq!(h.status().await["sessions"], json!([]));

    assert_eq!(
        h.heartbeat("s1").await.status,
        404,
        "an expired entry must register again"
    );

    // The id is free again: another secret registers it.
    let other_secret = support::secret("session-b");
    let other = session("s1", "e2", &other_secret);
    let out = h
        .register(&request(
            "s1",
            "e2",
            other.port(),
            Some("sess"),
            &other_secret,
        ))
        .await;
    assert_eq!(out.status, 200);
}

#[tokio::test]
async fn unregister_drops_the_entry() {
    let h = Harness::new();
    let secret = secret("session-a");
    let first = session("s1", "e1", &secret);
    h.register(&request("s1", "e1", first.port(), Some("sess"), &secret))
        .await;
    assert_eq!(h.unregister("s1").await.status, 200);
    assert!(h.table.session("s1").is_none());
    assert_eq!(h.heartbeat("s1").await.status, 404);
    assert_eq!(h.heartbeat("nobody").await.status, 404);
}

#[tokio::test]
async fn a_session_without_session_id_is_unbound() {
    let h = Harness::new();
    let secret = secret("session-a");
    let first = session("s1", "e1", &secret);
    let out = h
        .register(&request("s1", "e1", first.port(), None, &secret))
        .await;
    assert_eq!(out.status, 200);
    assert_eq!(h.table.state_of("s1"), Some(proto::SessionState::Unbound));
    assert!(
        h.table.session("s1").is_some(),
        "unbound sessions stay addressable"
    );
    let status = h.status().await;
    assert_eq!(status["sessions"][0]["state"], "unbound");
    assert_eq!(status["sessions"][0]["session_id"], Value::Null);
}

#[tokio::test]
async fn the_table_answers_the_session_id_a_server_registered() {
    let h = Harness::new();
    let secret = secret("session-a");
    let (bound, unbound) = (session("s1", "e1", &secret), session("s2", "e1", &secret));
    for (id, fake, session_id) in [("s1", &bound, Some("sess-1")), ("s2", &unbound, None)] {
        let out = h
            .register(&request(id, "e1", fake.port(), session_id, &secret))
            .await;
        assert_eq!(out.status, 200, "{id}");
    }
    assert_eq!(h.table.session_id("s1").as_deref(), Some("sess-1"));
    assert_eq!(h.table.session_id("s2"), None, "unbound has no session");
    assert_eq!(h.table.session_id("nobody"), None);
    h.clock.advance(REGISTRATION_TTL);
    assert_eq!(h.table.session_id("s1"), None, "a lapsed entry is gone");
}

/// A session whose `api.gate` lies outside the daemon's range stays listed
/// and addressable, but is told apart from a live one so nothing relays to it.
#[tokio::test]
async fn a_session_with_another_gate_api_is_incompatible() {
    let h = Harness::new();
    let secret = secret("session-a");
    let (old, current) = (session("s1", "e1", &secret), session("s2", "e1", &secret));
    let mut stale = request("s1", "e1", old.port(), Some("sess-1"), &secret);
    stale.api.gate = 2;
    assert_eq!(h.register(&stale).await.status, 200);
    let fresh = request("s2", "e1", current.port(), Some("sess-2"), &secret);
    assert_eq!(h.register(&fresh).await.status, 200);

    assert_eq!(
        h.table.state_of("s1"),
        Some(proto::SessionState::Incompatible)
    );
    assert_eq!(h.table.state_of("s2"), Some(proto::SessionState::Live));
    assert!(h.table.session("s1").is_some(), "still addressable");
    let status = h.status().await;
    assert_eq!(status["sessions"][0]["state"], "incompatible");
    assert_eq!(status["sessions"][1]["state"], "live");

    // Registering again with a supported api makes it live.
    stale.api.gate = 1;
    assert_eq!(h.register(&stale).await.status, 200);
    assert_eq!(h.table.state_of("s1"), Some(proto::SessionState::Live));
}

/// A registrant that cannot be the session it names gets no entry and no
/// secret: no control token, a taken id, or a port that belongs to another
/// session each end in a refusal that changes nothing.
#[tokio::test]
async fn fake_registrant_refused() {
    let h = Harness::new();
    let (real_secret, fake_secret) = (secret("session-a"), secret("fake-registrant"));
    let real = session("s1", "e1", &real_secret);
    let fake = session("s1", "e9", &fake_secret);
    h.register(&request(
        "s1",
        "e1",
        real.port(),
        Some("sess"),
        &real_secret,
    ))
    .await;

    // Without the control token (another OS user cannot read it).
    let body = serde_json::to_vec(&request("s2", "e9", fake.port(), Some("x"), &fake_secret))
        .expect("body");
    let host = h.host();
    let out = h
        .send("POST", "/control/v1/register", &[("host", &host)], &body)
        .await;
    assert_eq!(out.status, 401);

    // With the token, the real session's id and another secret.
    let out = h
        .register(&request("s1", "e9", fake.port(), Some("x"), &fake_secret))
        .await;
    assert_eq!(out.status, 409);
    assert_eq!(fake.requests().len(), 0, "the loser is never contacted");

    // With the token, another id and the real session's port: the real
    // session cannot answer for the fake's secret.
    let out = h
        .register(&request("s2", "e9", real.port(), Some("x"), &fake_secret))
        .await;
    assert_eq!(out.status, 403);
    assert!(h.table.session("s2").is_none());
    assert!(!real.saw_bearer(&fake_secret));

    assert_eq!(h.table.session("s1").expect("kept").port, real.port());
    assert_eq!(
        h.status().await["sessions"].as_array().map(Vec::len),
        Some(1)
    );
    h.untouched();
}

/// A process that answers on the registered port with another secret is sent
/// nothing: the challenge fails, and the only request it sees is the challenge.
#[tokio::test]
async fn fake_responder_gets_no_secret() {
    let h = Harness::new();
    let (claimed, held) = (secret("session-a"), secret("squatter"));
    let squatter = session("s1", "e1", &held);
    let out = h
        .register(&request(
            "s1",
            "e1",
            squatter.port(),
            Some("sess"),
            &claimed,
        ))
        .await;
    assert_eq!(out.status, 403);
    assert!(h.table.session("s1").is_none());
    h.table.poll().await;

    let seen = squatter.requests();
    assert_ne!(seen.len(), 0, "the squatter was challenged");
    for request in &seen {
        assert_eq!(request.path, "/gate/v1/identity");
        assert!(request.header("authorization").is_none());
        assert!(!request.query.contains(&claimed));
        assert!(!String::from_utf8_lossy(&request.body).contains(&claimed));
    }
    assert!(!squatter.saw_bearer(&claimed));
    h.untouched();
}

#[tokio::test]
async fn status_lists_sessions_sorted_and_holds_no_secret() {
    let h = Harness::new();
    let (secret_a, secret_b) = (secret("session-a"), secret("session-b"));
    let (a, b) = (
        session("s1", "e1", &secret_a),
        session("s2", "e1", &secret_b),
    );
    h.register(&request("s2", "e1", b.port(), Some("two"), &secret_b))
        .await;
    h.register(&request("s1", "e1", a.port(), None, &secret_a))
        .await;

    let out = h.call("GET", "/control/v1/status", b"").await;
    assert_eq!(out.status, 200);
    let status = out.json();
    assert_eq!(status["reachable"], true);
    assert_eq!(status["control_port"], CONTROL_PORT);
    let sessions = status["sessions"].as_array().expect("sessions");
    let ids: Vec<_> = sessions.iter().map(|s| s["server_id"].as_str()).collect();
    assert_eq!(ids, [Some("s1"), Some("s2")]);
    assert_eq!(sessions[1]["state"], "live");
    assert_eq!(sessions[1]["session_id"], "two");
    assert_eq!(sessions[1]["worktree"], "/work/tree");
    assert_eq!(sessions[1]["open_decisions"], 0);
    let text = String::from_utf8_lossy(&out.body).into_owned();
    for hidden in [&secret_a, &secret_b, &h.token] {
        assert!(!text.contains(hidden.as_str()), "status holds no secret");
    }
}

// ---------------------------------------------------------------------------
// Summary polling
// ---------------------------------------------------------------------------

#[tokio::test]
async fn summaries_are_polled_with_the_session_secret() {
    let h = Harness::new();
    assert!(!h.table.has_open_one_way(), "nothing is open before a poll");
    let secret = secret("session-a");
    let first = session("s1", "e1", &secret);
    h.register(&request("s1", "e1", first.port(), Some("sess"), &secret))
        .await;
    script_summary(&first, &summary("s1", &["two_way", "one_way"]));

    h.table.poll().await;
    let polled = first.calls_to("/gate/v1/summary");
    assert_eq!(polled.len(), 1);
    assert_eq!(polled[0].bearer(), Some(secret.as_str()));
    let kept = h.table.summary("s1").expect("a summary");
    assert_eq!((kept.total, kept.decisions.len()), (2, 2));
    assert!(h.table.has_open_one_way());
    assert_eq!(h.status().await["sessions"][0]["open_decisions"], 2);

    // The pairing trigger reads the last answer: a session that now reports
    // only a two-way decision no longer asks for one.
    script_summary(&first, &summary("s1", &["two_way"]));
    h.table.poll().await;
    assert!(!h.table.has_open_one_way());
    assert_eq!(h.status().await["sessions"][0]["open_decisions"], 1);

    // A dropped session takes its summary with it.
    script_summary(&first, &summary("s1", &["one_way"]));
    h.table.poll().await;
    assert!(h.table.has_open_one_way());
    h.unregister("s1").await;
    assert!(h.table.summary("s1").is_none());
    assert!(!h.table.has_open_one_way());
}

#[tokio::test]
async fn an_unusable_summary_is_ignored() {
    let h = Harness::new();
    let secret = secret("session-a");
    let first = session("s1", "e1", &secret);
    h.register(&request("s1", "e1", first.port(), Some("sess"), &secret))
        .await;
    let mut wrong_server = summary("s1", &["one_way"]);
    wrong_server["server_id"] = json!("s2");
    let mut unknown_field = summary("s1", &["one_way"]);
    unknown_field["extra"] = json!(true);
    let bodies = [
        Reply::json(200, &wrong_server),
        Reply::json(200, &unknown_field),
        Reply::json(200, &json!([])),
        Reply {
            status: 200,
            body: b"not json".to_vec(),
        },
        Reply::json(500, &summary("s1", &["one_way"])),
        Reply::status(404),
    ];
    for reply in bodies {
        first.script("GET", "/gate/v1/summary", reply);
        h.table.poll().await;
        assert!(h.table.summary("s1").is_none());
        assert!(!h.table.has_open_one_way());
    }
    script_summary(&first, &summary("s1", &["one_way"]));
    h.table.poll().await;
    assert!(
        h.table.has_open_one_way(),
        "a good answer after bad ones counts"
    );
}

// ---------------------------------------------------------------------------
// SessionClient
// ---------------------------------------------------------------------------

#[tokio::test]
async fn session_client_challenges_first_then_sends_the_bearer() {
    let secret = secret("session-a");
    let fake = session("s1", "e1", &secret);
    fake.script(
        "GET",
        "/gate/v1/summary",
        Reply::json(200, &summary("s1", &[])),
    );
    fake.script(
        "POST",
        "/gate/v1/input",
        Reply::json(200, &json!({"ok": true})),
    );
    fake.script("GET", "/gate/v1/missing", Reply::status(404));

    let client = SessionClient::connect(fake.port(), "s1", "e1", &secret)
        .await
        .expect("the session answers the challenge");
    assert_eq!(client.port(), fake.port());

    let got = client.get("/summary").await.expect("get");
    assert_eq!(got.status, 200);
    assert_eq!(
        serde_json::from_slice::<Value>(&got.body).expect("json")["server_id"],
        "s1"
    );
    let payload = br#"{"envelope":{},"action":{}}"#.to_vec();
    let posted = client.post("/input", payload.clone()).await.expect("post");
    assert_eq!(posted.status, 200);
    assert_eq!(
        client
            .get("/missing")
            .await
            .expect("a 404 is an answer")
            .status,
        404
    );

    let seen = fake.requests();
    assert_eq!(seen[0].path, "/gate/v1/identity");
    let host = format!("127.0.0.1:{}", fake.port());
    for request in &seen {
        assert_eq!(request.header("host"), Some(host.as_str()));
        if request.path == "/gate/v1/identity" {
            assert!(request.header("authorization").is_none());
        } else {
            assert_eq!(request.bearer(), Some(secret.as_str()), "{}", request.path);
        }
    }
    let input = fake.calls_to("/gate/v1/input");
    assert_eq!(input[0].body, payload, "the body travels as given");
    assert_eq!(input[0].header("content-type"), Some("application/json"));
    assert!(
        !format!("{client:?}").contains(&secret),
        "Debug hides the secret"
    );
}

/// A session that answers the challenge with another secret is never sent the
/// real one, whether the client asks it anything else or not.
#[tokio::test]
async fn session_client_refuses_a_wrong_secret() {
    let (claimed, held) = (secret("session-a"), secret("squatter"));
    let squatter = session("s1", "e1", &held);
    let err = SessionClient::connect(squatter.port(), "s1", "e1", &claimed)
        .await
        .expect_err("a foreign proof");
    assert!(matches!(err, ClientError::Identity), "{err}");
    assert!(!err.to_string().contains(&claimed));
    assert!(!squatter.saw_bearer(&claimed));
    assert!(
        squatter
            .requests()
            .iter()
            .all(|r| r.path == "/gate/v1/identity")
    );

    // A proof for another server id or epoch fails the same way.
    let right = session("s1", "e1", &claimed);
    for (server_id, epoch) in [("s2", "e1"), ("s1", "e2")] {
        let err = SessionClient::connect(right.port(), server_id, epoch, &claimed)
            .await
            .expect_err("bound to the id and epoch");
        assert!(matches!(err, ClientError::Identity), "{err}");
    }
    assert!(!right.saw_bearer(&claimed));
}

#[tokio::test]
async fn session_client_refuses_a_proof_made_for_another_port() {
    let secret = secret("session-a");
    let real = session("s1", "e1", &secret);
    let relay = Forwarder::to(real.port()).await;
    let err = SessionClient::connect(relay.port, "s1", "e1", &secret)
        .await
        .expect_err("the proof names the real port");
    assert!(matches!(err, ClientError::Identity), "{err}");
    assert!(!real.saw_bearer(&secret));
    relay.stop().await;
}

#[tokio::test]
async fn session_client_reports_an_unreachable_session() {
    let port = {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("bind");
        listener.local_addr().expect("addr").port()
    };
    let err = SessionClient::connect(port, "s1", "e1", &secret("session-a"))
        .await
        .expect_err("nothing listens");
    assert!(matches!(err, ClientError::Unreachable), "{err}");
}

#[tokio::test]
async fn session_client_reads_back_its_registration() {
    let secret = secret("session-a");
    let fake = session("s1", "e7", &secret);
    let client = SessionClient::connect(fake.port(), "s1", "e7", &secret)
        .await
        .expect("the session answers the challenge");
    assert_eq!(client.server_id(), "s1");
    assert_eq!(client.epoch(), "e7");
    assert_eq!(client.port(), fake.port());
}

/// A raw call carries the caller's headers and returns the answer's, but the
/// daemon's own `Host` and credential always win, and the identity challenge
/// runs first without the caller's headers.
#[tokio::test]
async fn session_client_raw_get_sends_chosen_headers_and_returns_the_answers() {
    let secret = secret("session-a");
    let fake = session("s1", "e1", &secret);
    fake.script(
        "GET",
        "/gate/v1/c/page",
        Reply::json(200, &json!({"page": true})),
    );
    let client = SessionClient::connect(fake.port(), "s1", "e1", &secret)
        .await
        .expect("connect");

    let mut chosen = HeaderMap::new();
    chosen.insert("accept", HeaderValue::from_static("text/html"));
    chosen.insert("host", HeaderValue::from_static("evil.example"));
    chosen.insert("authorization", HeaderValue::from_static("Bearer forged"));
    let answer = client
        .get_raw("/c/page?tab=2", &chosen, Duration::from_secs(5))
        .await
        .expect("a raw get");
    assert_eq!(answer.status, 200);
    assert_eq!(
        answer
            .headers
            .get("content-type")
            .map(HeaderValue::as_bytes),
        Some(b"application/json".as_slice())
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&answer.body).expect("json"),
        json!({"page": true})
    );

    let seen = fake.requests();
    // `connect` challenged once; the raw call challenged again before sending.
    assert_eq!(seen.len(), 3);
    assert_eq!(
        seen[1].path, "/gate/v1/identity",
        "the challenge goes first"
    );
    assert!(seen[1].header("accept").is_none());
    let call = &seen[2];
    assert_eq!(call.path, "/gate/v1/c/page");
    assert_eq!(call.query, "tab=2");
    assert_eq!(call.header("accept"), Some("text/html"));
    let host = format!("127.0.0.1:{}", fake.port());
    assert_eq!(call.header("host"), Some(host.as_str()));
    assert_eq!(call.bearer(), Some(secret.as_str()));
    assert!(!fake.saw_bearer("forged"));

    let missing = client
        .get_raw("/c/none", &HeaderMap::new(), Duration::from_secs(5))
        .await
        .expect("a 404 is an answer");
    assert_eq!(missing.status, 404);
    let err = client
        .get_raw("no-slash", &HeaderMap::new(), Duration::from_secs(5))
        .await
        .expect_err("a path below /gate/v1");
    assert!(matches!(err, ClientError::BadPath), "{err}");
}

/// The deadline of a raw call is the caller's, not the client's default.
#[tokio::test]
async fn session_client_raw_get_gives_up_at_its_own_deadline() {
    let secret = secret("session-a");
    let stalled = Stall::start("s1", "e1", &secret).await;
    let client = SessionClient::connect(stalled.port, "s1", "e1", &secret)
        .await
        .expect("a stalled session still proves its identity");
    // The guard fails the test if the call outlives the client's default deadline.
    let outcome = tokio::time::timeout(
        Duration::from_secs(4),
        client.get_raw("/c/slow", &HeaderMap::new(), Duration::from_millis(300)),
    )
    .await
    .expect("the caller's deadline fires first");
    assert!(matches!(outcome, Err(ClientError::Timeout)));
    stalled.stop().await;
}

/// The socket open challenges first, then upgrades with the daemon's own
/// `Host`, `Origin`, credential and subprotocol, and hands frames both ways.
#[tokio::test]
async fn session_client_opens_the_socket_after_the_challenge() {
    let secret = secret("session-a");
    let upstream = Upstream::start("s1", "e1", &secret).await;
    let client = SessionClient::connect(upstream.port, "s1", "e1", &secret)
        .await
        .expect("connect");

    let mut socket = client.open_socket().await.expect("the socket opens");
    let hello = socket.recv().await.expect("a frame").expect("no error");
    assert_eq!(hello, Message::text("hello"));
    socket.send(Message::text("ping")).await.expect("send");
    let echoed = socket.recv().await.expect("a frame").expect("no error");
    assert_eq!(echoed, Message::text("ping"));

    // `connect` challenged once, then the open challenged before it upgraded.
    assert_eq!(upstream.routes(), ["identity", "identity", "ws"]);
    assert!(upstream.headers(1).get("authorization").is_none());
    let upgrade = upstream.headers(2);
    let text = |name: &str| upgrade.get(name).and_then(|value| value.to_str().ok());
    let authority = format!("127.0.0.1:{}", upstream.port);
    assert_eq!(text("host"), Some(authority.as_str()));
    assert_eq!(text("origin"), Some(format!("http://{authority}").as_str()));
    assert_eq!(
        text("authorization"),
        Some(format!("Bearer {secret}").as_str())
    );
    assert_eq!(text("sec-websocket-protocol"), Some("hex.console.v1"));

    socket
        .close(Some(CloseFrame {
            code: CloseCode::Normal,
            reason: "done".into(),
        }))
        .await
        .expect("close");
    upstream.stop().await;
}

/// A session that answers the upgrade with a plain status opens no socket.
#[tokio::test]
async fn session_client_socket_open_reports_a_refused_upgrade() {
    let secret = secret("session-a");
    let fake = session("s1", "e1", &secret);
    fake.script("GET", "/gate/v1/c/ws/v1", Reply::status(403));
    let client = SessionClient::connect(fake.port(), "s1", "e1", &secret)
        .await
        .expect("connect");
    let err = client.open_socket().await.expect_err("no upgrade");
    assert!(matches!(err, ClientError::BadResponse), "{err}");
    assert!(
        !fake.calls_to("/gate/v1/c/ws/v1").is_empty(),
        "the upgrade was tried after the challenge"
    );
}

// ---------------------------------------------------------------------------
// The real listener
// ---------------------------------------------------------------------------

/// The control listener binds `127.0.0.1` and no other address, and over the
/// socket the same checks hold as in process.
#[tokio::test]
async fn listener_is_loopback_only_and_checks_origin_host_and_token() {
    let listener = control::bind().await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    assert_eq!(addr.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
    let port = addr.port();
    assert!(
        TcpStream::connect(("::1", port)).await.is_err(),
        "the listener is not on ::1"
    );
    let h = Harness::build(port, StaticConfig::default(), |_| {});
    let router = h.router.clone();
    let server = tokio::spawn(async move { axum::serve(listener, router).await });

    let http = reqwest::Client::new();
    let url = format!("http://127.0.0.1:{port}/control/v1/status");
    let status = |request: reqwest::RequestBuilder| async move {
        request.send().await.expect("answer").status().as_u16()
    };
    assert_eq!(status(http.get(&url).bearer_auth(&h.token)).await, 200);
    assert_eq!(status(http.get(&url)).await, 401);
    assert_eq!(
        status(http.get(&url).bearer_auth(secret("other"))).await,
        401
    );
    assert_eq!(
        status(
            http.get(&url)
                .bearer_auth(&h.token)
                .header("origin", "http://evil.example")
        )
        .await,
        403
    );
    assert_eq!(
        status(
            http.get(&url)
                .bearer_auth(&h.token)
                .header("host", format!("localhost:{port}"))
        )
        .await,
        403
    );
    let hello = http
        .get(format!(
            "http://127.0.0.1:{port}/control/v1/hello?nonce={NONCE}"
        ))
        .send()
        .await
        .expect("hello");
    assert_eq!(hello.status().as_u16(), 200);
    let bytes = hello.bytes().await.expect("body");
    assert_eq!(verified_hello(&h.fakes.forger, &bytes).control_port, port);

    server.abort();
    assert!(server.await.expect_err("aborted").is_cancelled());
}

#[test]
fn secrets_never_show_in_debug_output() {
    let h_token = secret("control-token");
    let table = Arc::new(SessionTable::new(Arc::new(support::ManualClock::new())));
    let (state, _) = common::state_fakes::fakes(StaticConfig::default());
    let control = Control::new(state, table, &h_token, CONTROL_PORT);
    assert!(!format!("{control:?}").contains(&h_token));
}

// ---------------------------------------------------------------------------
// pairing, unpair, key reset and status: the routes the command line drives
// ---------------------------------------------------------------------------

const ADMIN_ROUTES: [(&str, &str); 6] = [
    ("POST", "/control/v1/drain"),
    ("POST", "/control/v1/pair"),
    ("GET", "/control/v1/pair/pending?code=ABCDEFGH"),
    ("POST", "/control/v1/pair/confirm"),
    ("POST", "/control/v1/unpair"),
    ("POST", "/control/v1/key/reset"),
];

#[tokio::test]
async fn admin_routes_need_the_token_and_refuse_origin() {
    let rig = Rig::new(linux());
    let host = rig.h.host();
    for (method, path) in ADMIN_ROUTES {
        let out = rig.h.send(method, path, &[("host", &host)], b"{}").await;
        assert_eq!(out.status, 401, "{method} {path}");
        assert_eq!(out.error(), "unauthorized");
        let bearer = rig.h.bearer();
        let out = rig
            .h
            .send(
                method,
                path,
                &[
                    ("host", &host),
                    ("authorization", &bearer),
                    ("origin", "http://hex-gate.localhost:7741"),
                ],
                b"{}",
            )
            .await;
        assert_eq!(out.status, 403, "{method} {path}");
    }
    assert!(rig.opener.opened.lock().expect("lock").is_empty());
    assert_eq!(rig.keys.resets.load(Ordering::SeqCst), 0);
    assert_eq!(rig.drained.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn admin_routes_without_their_handles_are_unavailable() {
    let h = Harness::new();
    for (method, path, body) in [
        ("POST", "/control/v1/drain", json!({})),
        ("POST", "/control/v1/pair", json!({"mode": "auto"})),
        ("GET", "/control/v1/pair/pending?code=ABCDEFGH", json!({})),
        (
            "POST",
            "/control/v1/pair/confirm",
            json!({"code": "ABCDEFGH", "accept": true}),
        ),
        ("POST", "/control/v1/unpair", json!({"all": true})),
        ("POST", "/control/v1/key/reset", json!({"confirm": "x"})),
    ] {
        let out = h.call(method, path, body.to_string().as_bytes()).await;
        assert_eq!(out.status, 503, "{method} {path}");
        assert_eq!(out.error(), "unavailable");
    }
}

#[tokio::test]
async fn pair_auto_opens_the_page_and_says_so() {
    let rig = Rig::new(linux());
    let out = rig.post("/control/v1/pair", &json!({"mode": "auto"})).await;
    assert_eq!(out.status, 200, "{}", String::from_utf8_lossy(&out.body));
    let body = out.json();
    assert_eq!(body["opened"], json!(true));
    assert_eq!(body["code"], Value::Null);
    assert_eq!(body["urls"], json!([]));
    assert_eq!(rig.opener.opened.lock().expect("lock").len(), 1);
}

#[tokio::test]
async fn pair_auto_reports_a_browser_that_did_not_open() {
    let rig = Rig::new(linux());
    rig.opener.fail.store(true, Ordering::SeqCst);
    let out = rig.post("/control/v1/pair", &json!({"mode": "auto"})).await;
    assert_eq!(out.status, 200);
    assert_eq!(out.json()["opened"], json!(false));

    let blocked = Rig::new(ssh());
    let out = blocked
        .post("/control/v1/pair", &json!({"mode": "auto"}))
        .await;
    assert_eq!(out.status, 200);
    assert_eq!(out.json()["opened"], json!(false));
    assert!(blocked.opener.opened.lock().expect("lock").is_empty());
}

#[tokio::test]
async fn pair_manual_answers_the_code_and_the_urls_and_opens_nothing() {
    let rig = Rig::new(linux());
    let out = rig
        .post("/control/v1/pair", &json!({"mode": "manual"}))
        .await;
    assert_eq!(out.status, 200);
    let body = out.json();
    assert_eq!(body["opened"], json!(false));
    let code = body["code"].as_str().expect("a code");
    assert_eq!(code.len(), 8);
    assert!(code.bytes().all(|b| matches!(b, b'A'..=b'Z' | b'2'..=b'7')));
    assert_eq!(
        body["urls"],
        json!([
            "http://hex-gate.localhost:7741/pair",
            "http://localhost:7741/pair",
            "http://forward.example:9000/pair",
        ])
    );
    assert!(rig.opener.opened.lock().expect("lock").is_empty());
}

#[tokio::test]
async fn pair_refuses_a_body_that_is_not_a_mode() {
    let rig = Rig::new(linux());
    for body in [
        json!({}),
        json!({"mode": "both"}),
        json!({"mode": "auto", "extra": 1}),
        json!({"mode": 1}),
    ] {
        let out = rig.post("/control/v1/pair", &body).await;
        assert_eq!(out.status, 400, "{body}");
        assert_eq!(out.error(), "invalid");
    }
    let out = rig
        .h
        .call(
            "POST",
            "/control/v1/pair",
            br#"{"mode":"auto","mode":"manual"}"#,
        )
        .await;
    assert_eq!(out.status, 400, "a duplicate key is refused");
    assert!(rig.opener.opened.lock().expect("lock").is_empty());
}

#[tokio::test]
async fn pending_answers_204_when_no_browser_typed_the_code() {
    let rig = Rig::new(ssh());
    let offer = rig.pairing.manual_offer();
    for code in [offer.code.as_str(), "ZZZZZZZZ"] {
        let out = rig
            .h
            .call("GET", &format!("/control/v1/pair/pending?code={code}"), b"")
            .await;
        assert_eq!(out.status, 204, "{code}");
        assert_eq!(out.body.len(), 0);
    }
    let out = rig.h.call("GET", "/control/v1/pair/pending", b"").await;
    assert_eq!(out.status, 400, "the code is required");
}

#[tokio::test]
async fn pending_holds_until_a_browser_types_the_code_and_cuts_the_agent() {
    let rig = Rig::seeded(ssh(), &[], Duration::from_secs(10));
    let offer = rig.pairing.manual_offer();
    let agent = "A".repeat(100);
    let uri = format!("/control/v1/pair/pending?code={}", offer.code);
    let (out, typed) = tokio::join!(rig.h.call("GET", &uri, b""), async {
        tokio::time::sleep(Duration::from_millis(150)).await;
        rig.type_code(&offer.code, &agent).await
    });
    assert_eq!(typed["state"], json!("waiting"));
    assert_eq!(out.status, 200, "{}", String::from_utf8_lossy(&out.body));
    assert_eq!(
        out.json(),
        json!({"ua": "A".repeat(60), "origin": "http://hex-gate.localhost:7741"})
    );
    let again = rig.h.call("GET", &uri, b"").await;
    assert_eq!(
        again.status, 200,
        "the browser stays pending until answered"
    );
}

#[tokio::test]
async fn confirm_accepts_and_the_browser_is_approved() {
    let rig = Rig::new(ssh());
    let offer = rig.pairing.manual_offer();
    let typed = rig.type_code(&offer.code, "Test/1.0").await;
    let ticket = typed["ticket"].as_str().expect("a ticket").to_owned();
    let out = rig
        .post(
            "/control/v1/pair/confirm",
            &json!({"code": offer.code, "accept": true}),
        )
        .await;
    assert_eq!(out.status, 200);
    let poll = Request::builder()
        .method("POST")
        .uri("/pair")
        .header("host", support::BROWSER_HOST)
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .body(Body::from(json!({"ticket": ticket}).to_string()))
        .expect("request");
    let Ok(response) = tower::ServiceExt::oneshot(rig.pairing.router(), poll).await;
    assert_eq!(response.status().as_u16(), 200);
    let again = rig
        .post(
            "/control/v1/pair/confirm",
            &json!({"code": offer.code, "accept": true}),
        )
        .await;
    assert_eq!(again.status, 404, "an answered code is spent");
    assert_eq!(again.error(), "not_pending");
}

#[tokio::test]
async fn confirm_refusal_burns_the_code() {
    let rig = Rig::new(ssh());
    let offer = rig.pairing.manual_offer();
    rig.type_code(&offer.code, "Test/1.0").await;
    let out = rig
        .post(
            "/control/v1/pair/confirm",
            &json!({"code": offer.code, "accept": false}),
        )
        .await;
    assert_eq!(out.status, 200);
    let uri = format!("/control/v1/pair/pending?code={}", offer.code);
    assert_eq!(rig.h.call("GET", &uri, b"").await.status, 204);
    let late = rig
        .post(
            "/control/v1/pair/confirm",
            &json!({"code": offer.code, "accept": true}),
        )
        .await;
    assert_eq!(late.status, 404);
}

#[tokio::test]
async fn confirm_without_a_waiting_browser_or_with_a_wrong_code_is_not_pending() {
    let rig = Rig::new(ssh());
    let offer = rig.pairing.manual_offer();
    for code in [offer.code.as_str(), "ZZZZZZZZ"] {
        let out = rig
            .post(
                "/control/v1/pair/confirm",
                &json!({"code": code, "accept": true}),
            )
            .await;
        assert_eq!(out.status, 404, "{code}");
        assert_eq!(out.error(), "not_pending");
    }
    for body in [
        json!({"code": offer.code}),
        json!({"accept": true}),
        json!({"code": offer.code, "accept": "yes"}),
    ] {
        assert_eq!(
            rig.post("/control/v1/pair/confirm", &body).await.status,
            400,
            "{body}"
        );
    }
}

#[tokio::test]
async fn unpair_answers_what_it_removed() {
    let rig = Rig::seeded(linux(), &["p01", "p02"], Duration::from_millis(50));
    let out = rig
        .post("/control/v1/unpair", &json!({"ids": ["p01", "p99"]}))
        .await;
    assert_eq!(out.status, 200, "{}", String::from_utf8_lossy(&out.body));
    assert_eq!(
        out.json(),
        json!({"removed": [{
            "id": "p01",
            "origin": "http://hex-gate.localhost:7741",
            "created": "2026-12-01T08:00:00Z",
            "last_seen": "2026-12-01T09:30:00Z",
        }]})
    );
    let ids: Vec<String> = rig.pairing.list().into_iter().map(|p| p.id).collect();
    assert_eq!(ids, ["p02"]);
    let revokes: Vec<Value> = rig
        .h
        .audit_lines()
        .into_iter()
        .filter(|line| line["event"] == json!("revoke"))
        .collect();
    assert_eq!(revokes.len(), 1);
    assert_eq!(revokes[0]["pairing"], json!("p01"));

    let none = rig
        .post("/control/v1/unpair", &json!({"ids": ["p99"]}))
        .await;
    assert_eq!(none.json(), json!({"removed": []}));
}

#[tokio::test]
async fn unpair_all_removes_every_pairing() {
    let rig = Rig::seeded(linux(), &["p01", "p02"], Duration::from_millis(50));
    let out = rig.post("/control/v1/unpair", &json!({"all": true})).await;
    assert_eq!(out.status, 200);
    let removed = out.json()["removed"].as_array().expect("a list").clone();
    let ids: Vec<&str> = removed.iter().filter_map(|p| p["id"].as_str()).collect();
    assert_eq!(ids, ["p01", "p02"]);
    assert_eq!(rig.pairing.list().len(), 0);
}

#[tokio::test]
async fn unpair_needs_exactly_ids_or_all() {
    let rig = Rig::seeded(linux(), &["p01"], Duration::from_millis(50));
    for body in [
        json!({}),
        json!({"ids": ["p01"], "all": true}),
        json!({"all": false}),
        json!({"ids": "p01"}),
        json!({"ids": ["p01"], "extra": 1}),
    ] {
        let out = rig.post("/control/v1/unpair", &body).await;
        assert_eq!(out.status, 400, "{body}");
    }
    assert_eq!(
        rig.pairing.list().len(),
        1,
        "a refused call removes nothing"
    );
}

#[tokio::test]
async fn key_reset_refuses_a_wrong_kid_and_changes_nothing() {
    let rig = Rig::new(linux());
    let before = rig.keys.kid();
    let out = rig
        .post("/control/v1/key/reset", &json!({"confirm": "0".repeat(32)}))
        .await;
    assert_eq!(out.status, 409);
    assert_eq!(out.error(), "confirm");
    assert_eq!(rig.keys.kid(), before);
    for body in [
        json!({}),
        json!({"confirm": 1}),
        json!({"confirm": before, "x": 1}),
    ] {
        assert_eq!(rig.post("/control/v1/key/reset", &body).await.status, 400);
    }
    assert_eq!(rig.keys.resets.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn key_reset_answers_the_old_and_the_new_kid() {
    let rig = Rig::new(linux());
    let old = rig.keys.kid();
    let out = rig
        .post("/control/v1/key/reset", &json!({"confirm": old}))
        .await;
    assert_eq!(out.status, 200, "{}", String::from_utf8_lossy(&out.body));
    let body = out.json();
    assert_eq!(body["old_kid"], json!(old));
    assert_eq!(body["kid"], json!(rig.keys.kid()));
    assert_ne!(body["kid"], body["old_kid"]);
    assert_eq!(body["trust_seq"], json!(5));
}

#[tokio::test]
async fn status_fills_trust_pin_audit_and_pairings_from_the_state() {
    let rig = Rig::seeded(linux(), &["p01", "p02"], Duration::from_millis(50));
    let status = rig.h.status().await;
    assert_eq!(status["trust_seq"], json!(4));
    assert_eq!(status["pin_kid"], json!(rig.keys.kid()));
    assert_eq!(
        status["audit"],
        json!({"seq": 7, "head": sha256_hex(b"audit head")})
    );
    assert_eq!(
        status["pairings"],
        json!([
            {
                "id": "p01",
                "origin": "http://hex-gate.localhost:7741",
                "created": "2026-12-01T08:00:00Z",
                "last_seen": "2026-12-01T09:30:00Z",
            },
            {
                "id": "p02",
                "origin": "http://hex-gate.localhost:7741",
                "created": "2026-12-02T08:00:00Z",
                "last_seen": "2026-12-02T09:30:00Z",
            },
        ])
    );
    assert_eq!(status["pairing_stalled"], json!(false));
}

#[tokio::test]
async fn status_without_the_handles_leaves_the_four_empty() {
    let status = Harness::new().status().await;
    assert_eq!(status["trust_seq"], Value::Null);
    assert_eq!(status["pin_kid"], Value::Null);
    assert_eq!(status["audit"], Value::Null);
    assert_eq!(status["pairings"], json!([]));
}

#[tokio::test]
async fn drain_runs_the_hook_and_answers_draining() {
    let rig = Rig::new(linux());
    let out = rig.post("/control/v1/drain", &json!({})).await;
    assert_eq!(out.status, 200, "{}", String::from_utf8_lossy(&out.body));
    assert_eq!(out.json(), json!({"schema_version": 1, "draining": true}));
    assert_eq!(rig.drained.load(Ordering::SeqCst), 1);
    let get = rig.h.call("GET", "/control/v1/drain", b"").await;
    assert_eq!(get.status, 405, "only POST drains");
    assert_eq!(rig.drained.load(Ordering::SeqCst), 1);
}

/// The drain answers only once its body is in: an answer ahead of the body
/// closes the connection under it, and the reset the late body draws can
/// destroy the answer before the caller reads it.
#[tokio::test]
async fn drain_answers_only_after_its_body_arrives() {
    let rig = Rig::new(linux());
    let (release, released) = tokio::sync::oneshot::channel::<()>();
    let body = Body::from_stream(futures_util::stream::once(async move {
        let _ = released.await;
        Ok::<_, std::convert::Infallible>(axum::body::Bytes::from_static(b"{}"))
    }));
    let request = Request::builder()
        .method("POST")
        .uri("/control/v1/drain")
        .header("host", rig.h.host())
        .header("authorization", rig.h.bearer())
        .header("content-type", "application/json")
        .body(body)
        .expect("request");
    let answer = tokio::spawn(tower::ServiceExt::oneshot(rig.h.router.clone(), request));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!answer.is_finished(), "the drain answered before its body");
    release.send(()).expect("release the body");
    let Ok(response) = answer.await.expect("the drain task");
    assert_eq!(response.status().as_u16(), 200);
}
