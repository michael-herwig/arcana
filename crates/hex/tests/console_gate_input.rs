//! The session side of the gate daemon's routes: the identity proof, the
//! per-session bearer, the summary and subject answers, the relayed read
//! routes, and the input receipt that dispatches a relayed action with
//! credential `paired`. The session runs in this process on a loopback port;
//! the requests are the ones the daemon's client sends. Envelopes, trust files
//! and pins are forged by the test kit; the session's clock is injected.
//!
//! Contracts: C-3311 (routes, identity, bearer, summary, subject bytes),
//! C-3343 (receipt order, 125 s nonce store, idempotent action id), C-3326
//! (input body), C-3056 (read-only), 0031 C-3101 and C-3102 (`paired`, never
//! `link`).

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;
#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use std::fs;
use std::io::Write as _;
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};

use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};
use common::loopfix::{LoopFix, sample_answer, sample_question};
use console_common::{block_on, http_client};
use hex::console::error::{ErrorBody, ErrorClass};
use hex::console::gate::input::{self as gate_input, Clock, Link};
use hex::console::http::{self, Credentials};
use hex::console::inbox::InboxFilter;
use hex::console::model::{Credential, InboxItem};
use hex::console::proto::{Ack, AckOutcome};
use hex::console::ws::run_as;
use hex::console::{Config, ConsoleState};
use hex::gate::proto::{self, Api, Client, IdentityResponse};
use hex::gate::trust::Watch;
use hex::queue::store;
use hex::queue::types::{Class, Credential as QueueCredential, Surface};
use hex::ulid;
use hex_testkit::gate::{
    FakeSession, Forger, GateEnv, InputSpec, TYPE_CONSENT, TYPE_INPUT, now_secs, sha256_hex,
};
use reqwest::Method;
use serde_json::{Value, json};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Error as WsError, HandshakeError, Message, WebSocket};
use tokio_util::sync::CancellationToken;

const SESSION: &str = "s-1";
const CHALLENGE: &str = "00112233445566778899aabbccddeeff";
const PRESS: &str = r#"{"path":"docs/a.md","control":"Approve"}"#;
const RECORD: &str = "docs/a.md";
const TEXT: &str = "# Title\n\nThe quick brown fox jumps.\n";

// --- small helpers --------------------------------------------------------------------

fn must<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

fn some<T>(option: Option<T>, what: &str) -> T {
    option.unwrap_or_else(|| panic!("{what}"))
}

fn at<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or(&Value::Null)
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    at(value, key).as_str().unwrap_or_default()
}

fn nonce(n: u8) -> String {
    BASE64_URL_SAFE_NO_PAD.encode([n; 16])
}

// --- the session under test -----------------------------------------------------------

/// The runtime that serves the console; dropping it stops the server.
struct Live {
    runtime: Option<tokio::runtime::Runtime>,
    cancel: CancellationToken,
    _server: JoinHandle<std::io::Result<()>>,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.cancel.cancel();
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

#[derive(PartialEq)]
enum Chain {
    Single,
    Reset,
}

struct Opts {
    read_only: bool,
    armed: bool,
    bound: bool,
    /// The trust chain holds an older, revoked key first.
    chain: Chain,
    /// The `server_id` and `epoch` to run under, else fresh ones.
    identity: Option<(String, String)>,
}

impl Opts {
    const fn new() -> Self {
        Self {
            read_only: false,
            armed: true,
            bound: true,
            chain: Chain::Single,
            identity: None,
        }
    }
}

struct Fx {
    fix: LoopFix,
    state: Arc<ConsoleState>,
    forger: Forger,
    env: GateEnv,
    secret: String,
    clock: Arc<AtomicU64>,
    port: u16,
    credentials: Arc<Credentials>,
    _live: Live,
}

fn clock_of(seconds: &Arc<AtomicU64>) -> Clock {
    let seconds = Arc::clone(seconds);
    Arc::new(move || UNIX_EPOCH + Duration::from_secs(seconds.load(Ordering::SeqCst)))
}

fn fx() -> Fx {
    fx_with(&Opts::new())
}

fn fx_with(opts: &Opts) -> Fx {
    let fix = LoopFix::new();
    fix.session(&[("queue", json!(1))]);
    let mut config = Config::new(fix.root(), fix.common_dir());
    config.read_only = opts.read_only;
    if let Some((server_id, epoch)) = &opts.identity {
        config.server_id.clone_from(server_id);
        config.epoch.clone_from(epoch);
    }
    let state = Arc::new(ConsoleState::new(config));
    if opts.bound {
        state.session.set_session(SESSION, true);
    }
    let forger = Forger::new("daemon");
    let env = must(GateEnv::new(), "the gate environment");
    if opts.chain == Chain::Reset {
        let old = Forger::new("old");
        let chain = Forger::trust_file(&[&old, &forger]);
        must(
            fs::write(env.trust_path(), chain.to_string()),
            "the trust file",
        );
        must(
            fs::write(env.pin_path(), forger.pin_file(2, "key_reset").to_string()),
            "the pin",
        );
    } else {
        must(forger.install(&env), "the trust and the pin");
    }
    let runtime = must(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build(),
        "a runtime",
    );
    let listener = must(runtime.block_on(http::bind(&state)), "the listener binds");
    let port = state.port();
    let cancel = CancellationToken::new();
    let credentials = Arc::new(Credentials::new());
    let server = runtime.spawn(http::serve(
        listener,
        Arc::clone(&state),
        Arc::clone(&credentials),
        cancel.clone(),
    ));
    let secret = format!("{}{}", ulid::next(), ulid::next());
    let clock = Arc::new(AtomicU64::new(now_secs()));
    if opts.armed {
        let watch = must(
            Watch::start(&env.trust_path(), &env.pin_path(), Instant::now()),
            "the watch starts",
        );
        let client = Client {
            name: "claude".to_owned(),
            version: "2.1.0".to_owned(),
        };
        gate_input::arm(
            &state,
            Link::new(&secret, watch, client).with_clock(clock_of(&clock)),
        );
    }
    Fx {
        fix,
        state,
        forger,
        env,
        secret,
        clock,
        port,
        credentials,
        _live: Live {
            runtime: Some(runtime),
            cancel,
            _server: server,
        },
    }
}

// --- requests -------------------------------------------------------------------------

enum Auth<'a> {
    None,
    Bearer(&'a str),
    Header(&'a str),
}

struct Reply {
    status: u16,
    headers: reqwest::header::HeaderMap,
    body: Vec<u8>,
}

impl Reply {
    fn json(&self) -> Value {
        must(serde_json::from_slice(&self.body), "a JSON body")
    }

    fn ack(&self) -> Ack {
        must(serde_json::from_slice(&self.body), "an ack body")
    }

    fn class(&self) -> ErrorClass {
        let body: ErrorBody = must(serde_json::from_slice(&self.body), "an error body");
        body.error.class
    }

    fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }
}

fn call(method: Method, url: &str, auth: &Auth<'_>, body: Option<Vec<u8>>) -> Reply {
    block_on(async {
        let mut request = http_client()
            .request(method, url)
            .header("Accept", "application/json");
        match auth {
            Auth::None => {}
            Auth::Bearer(secret) => request = request.bearer_auth(secret),
            Auth::Header(value) => request = request.header("Authorization", *value),
        }
        if let Some(body) = body {
            request = request
                .header("Content-Type", "application/json")
                .body(body);
        }
        let response = must(request.send().await, "the request is answered");
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let body = must(response.bytes().await, "the body reads").to_vec();
        Reply {
            status,
            headers,
            body,
        }
    })
}

impl Fx {
    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}/gate/v1{path}", self.port)
    }

    fn get(&self, path: &str) -> Reply {
        call(
            Method::GET,
            &self.url(path),
            &Auth::Bearer(&self.secret),
            None,
        )
    }

    fn get_with(&self, path: &str, auth: &Auth<'_>) -> Reply {
        call(Method::GET, &self.url(path), auth, None)
    }

    fn post(&self, path: &str, body: Vec<u8>) -> Reply {
        call(
            Method::POST,
            &self.url(path),
            &Auth::Bearer(&self.secret),
            Some(body),
        )
    }

    fn now(&self) -> u64 {
        self.clock.load(Ordering::SeqCst)
    }

    fn advance(&self, seconds: u64) {
        self.clock.fetch_add(seconds, Ordering::SeqCst);
    }

    fn server_id(&self) -> &str {
        &self.state.config.server_id
    }

    fn epoch(&self) -> &str {
        &self.state.config.epoch
    }

    /// An input spec for this session, issued at the injected now.
    fn spec(&self, id: &str, kind: &str, data: &str) -> InputSpec {
        let mut spec = InputSpec::new(self.server_id(), self.epoch(), SESSION, id);
        spec.iat = self.now();
        spec.exp = spec.iat + 60;
        kind.clone_into(&mut spec.action_kind);
        spec.data = data.as_bytes().to_vec();
        spec
    }

    /// Signs `spec` with the daemon's key and posts it with its own action.
    fn send(&self, spec: &InputSpec) -> (u16, Ack) {
        self.send_envelope(
            &self.forger.input(spec),
            &spec.action_id,
            &spec.action_kind,
            &spec.data,
        )
    }

    fn send_envelope(&self, envelope: &[u8], id: &str, kind: &str, data: &[u8]) -> (u16, Ack) {
        let reply = self.post("/input", input_body(envelope, id, kind, data));
        (reply.status, reply.ack())
    }

    fn items(&self) -> Vec<InboxItem> {
        must(
            self.state.inbox.list(&InboxFilter {
                state: None,
                limit: 100,
                cursor: None,
            }),
            "the inbox lists",
        )
        .items
    }

    /// Raises a record of `class` and returns its id.
    fn raise(&self, class: Class) -> String {
        let mut question = sample_question(&ulid::record_id());
        question.class = class;
        self.fix.write_question(&question);
        question.id
    }

    fn question_file(&self, id: &str) -> std::path::PathBuf {
        self.fix
            .common_dir()
            .join("hex")
            .join("queue")
            .join(id)
            .join("question.json")
    }

    /// Rewrites the trust file and the pin as a key reset to `new` would.
    fn reset_to(&self, new: &Forger) {
        let chain = Forger::trust_file(&[&self.forger, new]);
        must(
            fs::write(self.env.trust_path(), chain.to_string()),
            "the trust file",
        );
        must(
            fs::write(
                self.env.pin_path(),
                new.pin_file(2, "key_reset").to_string(),
            ),
            "the pin",
        );
    }
}

/// `{"envelope": ..., "action": {"id", "type", "data"}}` with `data` as the exact bytes given.
fn input_body(envelope: &[u8], id: &str, kind: &str, data: &[u8]) -> Vec<u8> {
    let mut body = br#"{"envelope":"#.to_vec();
    body.extend_from_slice(envelope);
    body.extend_from_slice(
        format!(r#","action":{{"id":"{id}","type":"{kind}","data":"#).as_bytes(),
    );
    body.extend_from_slice(data);
    body.extend_from_slice(b"}}");
    body
}

fn refusal_of(answer: &(u16, Ack)) -> (ErrorClass, String) {
    let (status, ack) = answer;
    assert!(!ack.ok, "{ack:?}");
    assert_eq!(ack.outcome, AckOutcome::NotApplied, "{ack:?}");
    let error = some(ack.error.as_ref(), "a refusal carries its error");
    assert_eq!(
        *status,
        error.class.http_status(),
        "the status is the class's: {ack:?}"
    );
    (error.class, error.message.clone())
}

/// The answer is a `policy` refusal that names `slug`, with nothing stored.
fn assert_policy(fx: &Fx, answer: &(u16, Ack), slug: &str) {
    let (class, message) = refusal_of(answer);
    assert_eq!(class, ErrorClass::Policy, "{slug}: {message}");
    assert!(message.contains(slug), "{slug}: {message}");
    assert!(
        fx.items().is_empty(),
        "{slug}: a refused input has no effect"
    );
}

fn assert_applied(answer: &(u16, Ack)) {
    let (status, ack) = answer;
    assert_eq!(*status, 200, "{ack:?}");
    assert!(ack.ok && ack.outcome == AckOutcome::Applied, "{ack:?}");
}

// --- C-3311: identity challenge -------------------------------------------------------

mod identity {
    use super::*;

    fn proof(fx: &Fx, challenge: &str) -> IdentityResponse {
        let reply = fx.get_with(&format!("/identity?challenge={challenge}"), &Auth::None);
        assert_eq!(reply.status, 200, "{}", reply.body_text());
        must(proto::from_slice(&reply.body), "an identity answer")
    }

    /// The proof is the hex HMAC over the label, challenge, server, epoch and port.
    #[test]
    fn proof_is_keyed_with_the_secret_over_the_session_and_port() {
        let fx = fx();
        let answer = proof(&fx, CHALLENGE);
        assert_eq!(answer.schema_version, 1);
        assert_eq!(answer.server_id, fx.server_id());
        assert_eq!(answer.epoch, fx.epoch());
        assert_eq!(
            answer.api,
            Api {
                ws: 1,
                hook: 1,
                gate: 1
            }
        );
        let expected =
            FakeSession::identity_proof(&fx.secret, CHALLENGE, fx.server_id(), fx.epoch(), fx.port);
        assert_eq!(answer.proof, expected);
        assert_ne!(
            answer.proof,
            FakeSession::identity_proof(&fx.secret, CHALLENGE, fx.server_id(), fx.epoch(), 7),
            "the port is part of the proof"
        );
        assert_ne!(
            proof(&fx, "ffeeddccbbaa99887766554433221100").proof,
            answer.proof,
            "the challenge is part of the proof"
        );
    }

    /// A proof made on one listener does not hold on another: with the same secret, server and
    /// epoch, only the port differs.
    #[test]
    fn proof_does_not_relay_to_another_listener() {
        let first = fx();
        let same = Opts {
            identity: Some((first.server_id().to_owned(), first.epoch().to_owned())),
            ..Opts::new()
        };
        let second = fx_with(&same);
        assert_ne!(first.port, second.port);
        // A second listener with another secret would differ for that reason alone, so
        // arm it with the first one's secret as well.
        let watch = must(
            Watch::start(
                &second.env.trust_path(),
                &second.env.pin_path(),
                Instant::now(),
            ),
            "the watch starts",
        );
        gate_input::arm(
            &second.state,
            Link::new(
                &first.secret,
                watch,
                Client {
                    name: "claude".to_owned(),
                    version: "2.1.0".to_owned(),
                },
            ),
        );
        assert_ne!(
            proof(&first, CHALLENGE).proof,
            proof(&second, CHALLENGE).proof
        );
    }

    /// The route needs no credential, and a wrong one changes nothing.
    #[test]
    fn needs_no_credential_and_ignores_a_wrong_one() {
        let fx = fx();
        let url = format!("/identity?challenge={CHALLENGE}");
        for auth in [Auth::None, Auth::Bearer("not-the-secret")] {
            let reply = fx.get_with(&url, &auth);
            assert_eq!(reply.status, 200, "{}", reply.body_text());
        }
    }

    /// A challenge is exactly 32 hex digits.
    #[test]
    fn a_malformed_challenge_is_invalid_input() {
        let fx = fx();
        for query in [
            "",
            "?challenge=",
            "?challenge=0011",
            "?challenge=00112233445566778899aabbccddeeff00",
            "?challenge=zz112233445566778899aabbccddeeff",
        ] {
            let reply = fx.get_with(&format!("/identity{query}"), &Auth::None);
            assert_eq!(reply.status, 400, "{query}");
            assert_eq!(reply.class(), ErrorClass::InvalidInput, "{query}");
        }
    }

    /// A session the daemon has not armed holds no secret: it proves nothing.
    #[test]
    fn an_unarmed_session_answers_unavailable() {
        let fx = fx_with(&Opts {
            armed: false,
            ..Opts::new()
        });
        let reply = fx.get_with(&format!("/identity?challenge={CHALLENGE}"), &Auth::None);
        assert_eq!(reply.status, 503);
        assert_eq!(reply.class(), ErrorClass::Unavailable);
        let reply = fx.get("/summary");
        assert_eq!(reply.status, 503);
        let reply = fx.post("/input", b"{}".to_vec());
        assert_eq!(reply.status, 503);
    }
}

// --- C-3311: the bearer ---------------------------------------------------------------

mod bearer {
    use super::*;

    const ROUTES: [(&str, &str); 7] = [
        ("GET", "/summary"),
        ("GET", "/subject/d00000000000000000000000000"),
        ("GET", "/c/"),
        ("GET", "/c/ws/v1"),
        ("POST", "/input"),
        ("POST", "/consent"),
        ("GET", "/nothing-here"),
    ];

    fn call_route(fx: &Fx, method: &str, path: &str, auth: &Auth<'_>) -> Reply {
        let method = must(Method::from_bytes(method.as_bytes()), "a method");
        let body = (method == Method::POST).then(|| b"{}".to_vec());
        call(method, &fx.url(path), auth, body)
    }

    /// Every route but `identity` needs the session's secret: none, a wrong one, a near miss,
    /// a truncated one and another scheme are all 401.
    #[test]
    fn every_route_needs_the_secret() {
        let fx = fx();
        let near = format!("{}0", fx.secret);
        let short = fx
            .secret
            .chars()
            .take(fx.secret.len() - 1)
            .collect::<String>();
        let basic = format!("Basic {}", fx.secret);
        let bare = fx.secret.clone();
        for (method, path) in ROUTES {
            for auth in [
                Auth::None,
                Auth::Bearer("wrong"),
                Auth::Bearer(&near),
                Auth::Bearer(&short),
                Auth::Bearer(""),
                Auth::Header(&basic),
                Auth::Header(&bare),
            ] {
                let reply = call_route(&fx, method, path, &auth);
                assert_eq!(reply.status, 401, "{method} {path}");
                assert_eq!(reply.class(), ErrorClass::Unauthorized, "{method} {path}");
                assert!(
                    !reply.body_text().contains(&fx.secret),
                    "the secret is never echoed"
                );
            }
        }
    }

    /// The secret of one session opens nothing on another.
    #[test]
    fn a_secret_is_per_session() {
        let first = fx();
        let second = fx();
        assert_ne!(first.secret, second.secret);
        assert_eq!(first.get("/summary").status, 200);
        assert_eq!(second.get("/summary").status, 200);
        let crossed = first.get_with("/summary", &Auth::Bearer(&second.secret));
        assert_eq!(crossed.status, 401);
        let crossed = second.get_with("/summary", &Auth::Bearer(&first.secret));
        assert_eq!(crossed.status, 401);
    }

    /// With the secret, an unknown route is 404 and a known one is served.
    #[test]
    fn with_the_secret_unknown_routes_are_404() {
        let fx = fx();
        let reply = fx.get("/nothing-here");
        assert_eq!(reply.status, 404);
        assert_eq!(reply.class(), ErrorClass::NotFound);
    }

    /// The session cookie of the console never stands in for the daemon's secret
    /// (0031 C-3101: session-port input is never `paired`).
    #[test]
    fn the_session_cookie_is_not_the_bearer() {
        let fx = fx();
        let token = fx.credentials.mint_first_hop();
        let exchange = call(
            Method::GET,
            &format!("http://127.0.0.1:{}/auth?t={token}", fx.port),
            &Auth::None,
            None,
        );
        assert_eq!(exchange.status, 303);
        let cookie = some(
            exchange
                .header("set-cookie")
                .and_then(|value| value.split(';').next()),
            "the exchange sets a cookie",
        )
        .to_owned();
        let spec = fx.spec("act-cookie", "press", PRESS);
        let body = input_body(
            &fx.forger.input(&spec),
            "act-cookie",
            "press",
            PRESS.as_bytes(),
        );
        let reply = block_on(async {
            let response = must(
                http_client()
                    .post(fx.url("/input"))
                    .header("Cookie", cookie)
                    .body(body)
                    .send()
                    .await,
                "answered",
            );
            response.status().as_u16()
        });
        assert_eq!(reply, 401);
        assert_eq!(fx.items().len(), 0);
    }
}

// --- C-3311: summary and subject ------------------------------------------------------

mod summary {
    use super::*;

    fn raise_numbered(fx: &Fx, n: usize, text: &str) -> String {
        let mut question = sample_question(&ulid::record_id());
        question.created = format!("2026-12-01T00:{n:02}:00Z");
        text.clone_into(&mut question.question);
        fx.fix.write_question(&question);
        question.id
    }

    #[test]
    fn the_object_has_the_session_the_client_and_the_counts() {
        let fx = fx();
        let two = fx.raise(Class::TwoWay);
        let one = fx.raise(Class::OneWay);
        let reply = fx.get("/summary");
        assert_eq!(reply.status, 200);
        let summary = reply.json();
        assert_eq!(at(&summary, "schema_version"), 1);
        assert_eq!(text(&summary, "server_id"), fx.server_id());
        assert_eq!(text(&summary, "session_id"), SESSION);
        assert_eq!(
            text(&summary, "worktree"),
            fx.fix.root().to_string_lossy().as_ref()
        );
        assert_eq!(text(at(&summary, "client"), "name"), "claude");
        assert_eq!(text(at(&summary, "client"), "version"), "2.1.0");
        assert_eq!(text(&summary, "state"), "idle");
        assert_eq!(at(&summary, "read_only"), false);
        assert_eq!(at(at(&summary, "inbox"), "pending"), 0);
        assert_eq!(at(&summary, "total"), 2);
        assert_eq!(at(&summary, "truncated"), false);
        let decisions = some(at(&summary, "decisions").as_array(), "a decision list");
        let class_of = |id: &str| {
            decisions
                .iter()
                .find(|decision| text(decision, "id") == id)
                .map(|decision| text(decision, "class").to_owned())
        };
        assert_eq!(class_of(&two).as_deref(), Some("two_way"));
        assert_eq!(class_of(&one).as_deref(), Some("one_way"));
        for decision in decisions {
            assert_eq!(text(decision, "title"), "Which way?");
            assert_ne!(text(decision, "created"), "");
        }
    }

    /// Only open decisions are listed, and the inbox count follows the pending items.
    #[test]
    fn closed_decisions_are_left_out_and_pending_items_are_counted() {
        let fx = fx();
        let open = fx.raise(Class::TwoWay);
        let answered = fx.raise(Class::TwoWay);
        fx.fix.write_answer(&sample_answer(&answered, "a"));
        let press = common_action("press", &json!({"path": RECORD, "control": "Go"}));
        let ack = run_as(&fx.state, "p1", press, Credential::Link);
        assert!(ack.ok, "{ack:?}");
        let summary = fx.get("/summary").json();
        let ids: Vec<&str> = some(at(&summary, "decisions").as_array(), "a list")
            .iter()
            .map(|decision| text(decision, "id"))
            .collect();
        assert_eq!(ids, [open.as_str()]);
        assert_eq!(at(&summary, "total"), 1);
        assert_eq!(at(at(&summary, "inbox"), "pending"), 1);
    }

    /// At most 50 decisions, oldest first, with `total` and `truncated` saying so.
    #[test]
    fn the_list_is_bounded_at_50_and_says_it_was_cut() {
        let fx = fx();
        let ids: Vec<String> = (0..53)
            .map(|n| raise_numbered(&fx, n, "Which way?"))
            .collect();
        let summary = fx.get("/summary").json();
        let listed: Vec<&str> = some(at(&summary, "decisions").as_array(), "a list")
            .iter()
            .map(|decision| text(decision, "id"))
            .collect();
        assert_eq!(listed.len(), 50);
        assert_eq!(at(&summary, "total"), 53);
        assert_eq!(at(&summary, "truncated"), true);
        let expected: Vec<&str> = ids.iter().take(50).map(String::as_str).collect();
        assert_eq!(listed, expected, "the oldest 50, in order");
    }

    /// A title is cut at 200 characters, never in the middle of one.
    #[test]
    fn a_title_is_cut_at_200_characters() {
        let fx = fx();
        raise_numbered(&fx, 0, &"é".repeat(300));
        raise_numbered(&fx, 1, &"x".repeat(200));
        let summary = fx.get("/summary").json();
        let titles: Vec<&str> = some(at(&summary, "decisions").as_array(), "a list")
            .iter()
            .map(|decision| text(decision, "title"))
            .collect();
        assert_eq!(titles, ["é".repeat(200), "x".repeat(200)]);
    }

    #[test]
    fn an_unbound_session_has_no_session_id_and_read_only_is_said() {
        let fx = fx_with(&Opts {
            bound: false,
            read_only: true,
            ..Opts::new()
        });
        let summary = fx.get("/summary").json();
        assert_eq!(at(&summary, "session_id"), &Value::Null);
        assert_eq!(at(&summary, "read_only"), true);
    }
}

mod subject {
    use super::*;

    fn subject(fx: &Fx, id: &str) -> Reply {
        fx.get(&format!("/subject/{id}"))
    }

    /// The answer carries the file's bytes exactly: the hash a consent signs is over them.
    #[test]
    fn the_bytes_are_the_files_exactly() {
        let fx = fx();
        let id = fx.raise(Class::OneWay);
        let path = fx.question_file(&id);
        // Whitespace after the JSON is part of the file and so of the signed hash.
        let mut file = must(
            fs::OpenOptions::new().append(true).open(&path),
            "question.json opens",
        );
        must(file.write_all(b"\n\n"), "the trailing bytes");
        drop(file);
        let on_disk = must(fs::read(&path), "question.json reads");
        let reply = subject(&fx, &id);
        assert_eq!(reply.status, 200, "{}", reply.body_text());
        let answer = reply.json();
        assert_eq!(at(&answer, "schema_version"), 1);
        assert_eq!(text(&answer, "id"), id);
        assert_eq!(text(&answer, "state"), "parked");
        let sent = must(
            BASE64_URL_SAFE_NO_PAD.decode(text(&answer, "question")),
            "the bytes are base64url",
        );
        assert_eq!(sent, on_disk);
        assert_eq!(sha256_hex(&sent), sha256_hex(&on_disk));
    }

    #[test]
    fn the_state_follows_the_record() {
        let fx = fx();
        let id = fx.raise(Class::TwoWay);
        fx.fix.write_answer(&sample_answer(&id, "a"));
        let answer = subject(&fx, &id).json();
        assert_eq!(text(&answer, "state"), "answered");
    }

    #[test]
    fn an_absent_record_is_404_and_a_bad_id_is_400() {
        let fx = fx();
        let absent = subject(&fx, &ulid::record_id());
        assert_eq!(absent.status, 404);
        assert_eq!(absent.class(), ErrorClass::NotFound);
        for bad in [
            "nope",
            "%2e%2e%2f%2e%2e%2fx",
            "d1",
            "D00000000000000000000000000",
        ] {
            let reply = subject(&fx, bad);
            assert_eq!(reply.status, 400, "{bad}");
            assert_eq!(reply.class(), ErrorClass::InvalidInput, "{bad}");
        }
    }
}

fn common_action(kind: &str, data: &Value) -> hex::console::proto::ClientAction {
    must(
        serde_json::from_value(json!({"type": kind, "data": data})),
        "the action parses",
    )
}

// --- C-3056: read-only ----------------------------------------------------------------

mod read_only {
    use super::*;

    /// Input and consent answer `policy` before anything is verified, and nothing is stored.
    #[test]
    fn input_and_consent_answer_policy() {
        let fx = fx_with(&Opts {
            read_only: true,
            ..Opts::new()
        });
        let valid = fx.spec("act-ro", "press", PRESS);
        let forged = Forger::new("someone else").input(&valid);
        for envelope in [fx.forger.input(&valid), forged] {
            let answer = fx.send_envelope(&envelope, "act-ro", "press", PRESS.as_bytes());
            let (class, message) = refusal_of(&answer);
            assert_eq!(class, ErrorClass::Policy);
            assert!(message.contains("read-only"), "{message}");
            assert!(
                !message.contains("untrusted_key"),
                "read-only is decided before the envelope: {message}"
            );
        }
        assert_eq!(fx.items().len(), 0);
        let consent = fx.post("/consent", b"{}".to_vec());
        assert_eq!(consent.status, 403);
        assert_eq!(consent.class(), ErrorClass::Policy);
        assert!(consent.body_text().contains("read-only"));
    }

    #[test]
    fn the_reads_are_still_served() {
        let fx = fx_with(&Opts {
            read_only: true,
            ..Opts::new()
        });
        assert_eq!(fx.get("/summary").status, 200);
        assert_eq!(
            fx.get_with(&format!("/identity?challenge={CHALLENGE}"), &Auth::None)
                .status,
            200
        );
    }
}

// --- C-3311: relayed reads ------------------------------------------------------------

mod relay_reads {
    use super::*;

    fn with_record(fx: &Fx) {
        let path = fx.fix.root().join(RECORD);
        must(
            fs::create_dir_all(some(path.parent(), "a parent")),
            "the directory",
        );
        must(fs::write(&path, TEXT), "the record is written");
        fx.fix.git(&["add", "-A"]);
        fx.fix.git(&["commit", "-q", "-m", "record"]);
    }

    /// A relayed page is the console's page under `data-hex-gate="1"`, with no cookie set.
    #[test]
    fn pages_are_the_consoles_marked_and_cookieless() {
        let fx = fx();
        with_record(&fx);
        for path in ["/c/", "/c/inbox", "/c/activity", "/c/r/docs/a.md"] {
            let reply = fx.get(path);
            assert_eq!(reply.status, 200, "{path}: {}", reply.body_text());
            assert!(
                reply
                    .header("content-type")
                    .is_some_and(|value| value.starts_with("text/html")),
                "{path}"
            );
            let body = reply.body_text();
            assert!(body.contains(r#"data-hex-gate="1""#), "{path}");
            assert!(reply.header("set-cookie").is_none(), "{path}");
        }
        assert!(
            fx.get("/c/r/docs/a.md")
                .body_text()
                .contains("quick brown fox")
        );
    }

    /// Only the console's read routes pass: no hook, no auth, no health, no gate, no traversal.
    #[test]
    fn nothing_but_the_read_routes_is_served() {
        let fx = fx();
        with_record(&fx);
        for path in [
            "/c/hook/v1/ingest",
            "/c/auth?t=x",
            "/c/healthz",
            "/c/gate/v1/summary",
            "/c/ws/v2",
            "/c/r/..%2f..%2fetc%2fpasswd",
            "/c/r/docs/%2e%2e/a.md",
            "/c/f/..%2f..%2fetc%2fpasswd",
        ] {
            let reply = fx.get(path);
            assert!(
                [400, 403, 404].contains(&reply.status),
                "{path}: {}",
                reply.status
            );
        }
        assert_eq!(fx.items().len(), 0);
    }

    type Ws = WebSocket<TcpStream>;

    struct Upgrade {
        bearer: Option<String>,
        origin: Option<String>,
    }

    fn upgrade(fx: &Fx, up: &Upgrade) -> Result<(Ws, Option<String>), (u16, Vec<u8>)> {
        let stream = must(TcpStream::connect(("127.0.0.1", fx.port)), "connects");
        must(
            stream.set_read_timeout(Some(Duration::from_secs(30))),
            "a read timeout",
        );
        let mut request = must(
            format!("ws://127.0.0.1:{}/gate/v1/c/ws/v1", fx.port).into_client_request(),
            "a request",
        );
        let headers = request.headers_mut();
        let mut put = |name: &'static str, value: &str| {
            headers.insert(name, must(value.parse(), "a header value"));
        };
        if let Some(bearer) = &up.bearer {
            put("Authorization", &format!("Bearer {bearer}"));
        }
        if let Some(origin) = &up.origin {
            put("Origin", origin);
        }
        put("Sec-WebSocket-Protocol", "hex.console.v1");
        match tokio_tungstenite::tungstenite::client(request, stream) {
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
            Err(other) => Err((0, other.to_string().into_bytes())),
        }
    }

    fn good(fx: &Fx) -> Upgrade {
        Upgrade {
            bearer: Some(fx.secret.clone()),
            origin: Some(format!("http://127.0.0.1:{}", fx.port)),
        }
    }

    fn recv(ws: &mut Ws) -> Value {
        loop {
            match must(ws.read(), "a frame in time") {
                Message::Text(frame) => {
                    return must(serde_json::from_str(frame.as_str()), "a JSON frame");
                }
                Message::Close(frame) => panic!("the socket closed: {frame:?}"),
                _ => {}
            }
        }
    }

    fn send(ws: &mut Ws, frame: &Value) {
        must(ws.send(Message::text(frame.to_string())), "the frame sends");
    }

    #[test]
    fn the_upgrade_needs_the_secret_and_a_matching_origin() {
        let fx = fx();
        let mut up = good(&fx);
        up.bearer = None;
        let (status, _) = some(upgrade(&fx, &up).err(), "no secret is refused");
        assert_eq!(status, 401);
        let mut up = good(&fx);
        up.origin = None;
        let (status, _) = some(upgrade(&fx, &up).err(), "no Origin is refused");
        assert_eq!(status, 403);
        let mut up = good(&fx);
        up.origin = Some("http://evil.example".to_owned());
        let (status, _) = some(upgrade(&fx, &up).err(), "a foreign Origin is refused");
        assert_eq!(status, 403);
    }

    /// Read frames pass to the console's socket; an input frame is acked `policy` and stores nothing.
    #[test]
    fn reads_pass_and_input_is_acked_policy() {
        let fx = fx();
        let (mut ws, protocol) = must(
            upgrade(&fx, &good(&fx)).map_err(|(status, _)| status),
            "the upgrade",
        );
        assert_eq!(protocol.as_deref(), Some("hex.console.v1"));
        assert_eq!(text(&recv(&mut ws), "type"), "welcome");
        send(
            &mut ws,
            &json!({"schema_version": 1, "id": "01JEB000000000000000000001", "type": "hello",
                    "data": {"subscriptions": [{"topic": "inbox"}], "pending_actions": []}}),
        );
        loop {
            let frame = recv(&mut ws);
            if text(&frame, "type") == "snapshot" {
                assert_eq!(text(at(&frame, "data"), "topic"), "inbox");
                break;
            }
        }
        send(
            &mut ws,
            &json!({"schema_version": 1, "id": "01JEB000000000000000000002", "type": "press",
                    "data": {"path": RECORD, "control": "Approve"}}),
        );
        loop {
            let frame = recv(&mut ws);
            if text(&frame, "type") == "ack" && text(&frame, "re") == "01JEB000000000000000000002" {
                assert_eq!(at(&frame, "ok"), false);
                assert_eq!(text(&frame, "outcome"), "not_applied");
                assert_eq!(text(at(&frame, "error"), "class"), "policy");
                break;
            }
        }
        assert!(
            fx.items().is_empty(),
            "no input action ran on the relay socket"
        );
    }
}

// --- C-3343: the input receipt --------------------------------------------------------

mod input {
    use super::*;

    /// A verified action is dispatched with credential `paired`, and never `link`.
    #[test]
    fn a_verified_press_is_dispatched_as_paired() {
        let fx = fx();
        let answer = fx.send(&fx.spec("act-1", "press", PRESS));
        assert_applied(&answer);
        let items = fx.items();
        assert_eq!(items.len(), 1);
        let item = some(items.first(), "one item");
        assert_eq!(item.id, "act-1");
        assert_eq!(item.credential, Credential::Paired);
        assert!(
            items.iter().all(|item| item.credential != Credential::Link),
            "a relayed input is never relabelled link"
        );
    }

    /// A `two_way` answer relayed by the gate is stored `paired` from the gate surface.
    #[test]
    fn a_decision_answer_is_stored_paired_from_the_gate() {
        let fx = fx();
        let id = fx.raise(Class::TwoWay);
        let data = json!({"decision": id, "option": "a"}).to_string();
        let answer = fx.send(&fx.spec("act-dec", "decision.answer", &data));
        assert_applied(&answer);
        let queue = some(
            must(store::read_queue(&fx.fix.common_dir()), "the queue reads"),
            "a queue",
        );
        let stored = some(
            queue.records.iter().find(|record| record.question.id == id),
            "the record",
        );
        let written = some(stored.answer.as_ref(), "an answer");
        assert_eq!(written.credential, QueueCredential::Paired);
        assert_eq!(written.origin.surface, Surface::Gate);
        assert_eq!(written.origin.server_id.as_deref(), Some(fx.server_id()));
        assert_eq!(written.origin.epoch.as_deref(), Some(fx.epoch()));
        assert!(
            fx.items()
                .iter()
                .all(|item| item.credential == Credential::Paired)
        );
    }

    /// `paired` cannot release a `one_way` decision: the queue refuses and nothing is written.
    #[test]
    fn a_paired_answer_cannot_release_a_one_way_decision() {
        let fx = fx();
        let id = fx.raise(Class::OneWay);
        let data = json!({"decision": id, "option": "a"}).to_string();
        let answer = fx.send(&fx.spec("act-one", "decision.answer", &data));
        let (class, _) = refusal_of(&answer);
        assert_eq!(class, ErrorClass::Policy);
        let queue = some(
            must(store::read_queue(&fx.fix.common_dir()), "the queue reads"),
            "a queue",
        );
        assert!(queue.records.iter().all(|record| record.answer.is_none()));
    }

    /// One refusal slug per failure; each leaves nothing stored and burns no later input.
    #[test]
    fn every_refusal_answers_policy_with_its_slug() {
        let fx = fx_with(&Opts {
            chain: Chain::Reset,
            ..Opts::new()
        });
        let kid = fx.forger.kid();
        let base = |id: &str| fx.spec(id, "press", PRESS);
        let signed = |spec: &InputSpec| fx.forger.input(spec);
        let mut cases: Vec<(&str, Vec<u8>, InputSpec)> = Vec::new();
        let mut case = |slug: &'static str, id: &str, edit: &dyn Fn(&mut InputSpec)| {
            let mut spec = base(id);
            edit(&mut spec);
            cases.push((slug, signed(&spec), spec));
        };
        case("binding_mismatch", "b-server", &|s| {
            s.server_id = "other".into();
        });
        case("binding_mismatch", "b-epoch", &|s| s.epoch = "other".into());
        case("binding_mismatch", "b-session", &|s| {
            s.session_id = "other".into();
        });
        case("expired", "e-past", &|s| {
            s.iat -= 120;
            s.exp -= 120;
        });
        case("expired", "e-future", &|s| {
            s.iat += 120;
            s.exp += 120;
        });
        let one = base("x-kind");
        let mut with_extra = one.body(kid);
        with_extra["extra"] = json!(1);
        let mut v2 = one.body(kid);
        v2["v"] = json!(2);
        let tampered = {
            let mut parts = fx
                .forger
                .parts(TYPE_INPUT, one.body(kid).to_string().as_bytes());
            if let Some(first) = parts.sig.first_mut() {
                *first ^= 1;
            }
            parts.to_bytes()
        };
        let old_key = Forger::new("old").input(&one);
        let stranger = Forger::new("stranger").input(&one);
        let consent_type = fx.forger.sign_json(TYPE_CONSENT, &one.body(kid));
        let unknown_field = fx.forger.sign_json(TYPE_INPUT, &with_extra);
        let unsupported = fx.forger.sign_json(TYPE_INPUT, &v2);
        for (slug, envelope) in [
            ("wrong_type", consent_type),
            ("untrusted_key", stranger),
            ("revoked_key", old_key),
            ("bad_signature", tampered),
            ("malformed", unknown_field),
            ("malformed", br#"{"nope":true}"#.to_vec()),
            ("unsupported_version", unsupported),
        ] {
            cases.push((slug, envelope, one.clone()));
        }
        for (slug, envelope, spec) in &cases {
            let answer = fx.send_envelope(envelope, &spec.action_id, "press", PRESS.as_bytes());
            assert_policy(&fx, &answer, slug);
        }
        assert_applied(&fx.send(&base("act-after")));
        assert_eq!(fx.items().len(), 1, "a later valid input still applies");
    }

    /// The trust file is read again at receipt: once gone, nothing verifies.
    #[test]
    fn a_missing_trust_file_refuses_trust_missing() {
        let fx = fx();
        assert_applied(&fx.send(&fx.spec("act-before", "press", PRESS)));
        must(fs::remove_file(fx.env.trust_path()), "the trust file goes");
        fx.advance(2);
        let answer = fx.send(&fx.spec("act-gone", "press", PRESS));
        let (class, message) = refusal_of(&answer);
        assert_eq!(class, ErrorClass::Policy);
        assert!(message.contains("trust_missing"), "{message}");
        assert_eq!(fx.items().len(), 1);
    }

    /// A key reset latches the session: the old key and the new one are both refused.
    #[test]
    fn a_key_reset_latches_the_old_and_the_new_key() {
        let fx = fx();
        let reset = Forger::new("next");
        fx.reset_to(&reset);
        fx.advance(2);
        let old = fx.send(&fx.spec("act-old", "press", PRESS));
        assert_policy(&fx, &old, "untrusted_key");
        let spec = fx.spec("act-new", "press", PRESS);
        let new = fx.send_envelope(&reset.input(&spec), "act-new", "press", PRESS.as_bytes());
        assert_policy(&fx, &new, "untrusted_key");
    }

    /// The digest covers the `data` bytes as sent; the same value spelled differently does not match.
    #[test]
    fn the_digest_covers_the_raw_data_bytes() {
        let fx = fx();
        let spaced = "{ \"path\" : \"docs/a.md\",\n \"control\":\"Approve\" }";
        let spec = fx.spec("act-raw", "press", spaced);
        let envelope = fx.forger.input(&spec);
        let respelled = fx.send_envelope(&envelope, "act-raw", "press", PRESS.as_bytes());
        assert_policy(&fx, &respelled, "binding_mismatch");
        let exact = fx.send_envelope(&envelope, "act-raw", "press", spaced.as_bytes());
        assert_applied(&exact);
    }

    /// An altered `data`, kind or id under a signed envelope is refused, ahead of the nonce.
    #[test]
    fn an_altered_action_is_refused_and_a_resend_applies_once() {
        let fx = fx();
        let spec = fx.spec("act-1", "press", PRESS);
        let envelope = fx.forger.input(&spec);
        assert_applied(&fx.send_envelope(&envelope, "act-1", "press", PRESS.as_bytes()));
        let other = r#"{"path":"docs/b.md","control":"Approve"}"#;
        for (id, kind, data) in [
            ("act-1", "press", other),
            ("act-1", "choose", PRESS),
            ("act-2", "press", PRESS),
        ] {
            let answer = fx.send_envelope(&envelope, id, kind, data.as_bytes());
            let (class, message) = refusal_of(&answer);
            assert_eq!(class, ErrorClass::Policy);
            assert!(
                message.contains("binding_mismatch"),
                "{id} {kind}: {message}"
            );
        }
        let resent = fx.send_envelope(&envelope, "act-1", "press", PRESS.as_bytes());
        let (class, message) = refusal_of(&resent);
        assert_eq!(class, ErrorClass::Policy);
        assert!(message.contains("replay"), "{message}");
        assert_eq!(fx.items().len(), 1, "the first applied once");
    }

    /// A nonce seen in the last 125 s is refused on any later connection; later it is
    /// forgotten.
    #[test]
    fn nonce_within_125s_refused() {
        let fx = fx();
        let mut spec = fx.spec("act-n", "press", PRESS);
        // The envelope outlives the window, so only the nonce store can refuse it.
        spec.exp = spec.iat + 300;
        let envelope = fx.forger.input(&spec);
        let post = || fx.send_envelope(&envelope, "act-n", "press", PRESS.as_bytes());
        assert_applied(&post());
        for waited in [0, 60, 65] {
            fx.advance(waited);
            let (class, message) = refusal_of(&post());
            assert_eq!(class, ErrorClass::Policy, "after {waited} s");
            assert!(message.contains("replay"), "{message}");
        }
        fx.advance(1);
        assert_applied(&post());
        assert_eq!(fx.items().len(), 1, "the action id still applies once");
    }

    /// An envelope the verifier accepts for as long as possible (issued 60 s ahead, valid
    /// 60 s) is `replay` at every instant it is still acceptable, so the window covers the
    /// skew plus the validity; one second more skew is `expired`, which ties the window to the
    /// verifier's skew.
    #[test]
    fn nonce_window_covers_the_acceptance_window() {
        let fx = fx();
        let mut late = fx.spec("act-late", "press", PRESS);
        late.iat = fx.now() + 55;
        late.exp = late.iat + 60;
        let late_envelope = fx.forger.input(&late);
        let post_late = || fx.send_envelope(&late_envelope, "act-late", "press", PRESS.as_bytes());
        assert_applied(&post_late());
        fx.advance(70);
        let (class, message) = refusal_of(&post_late());
        assert_eq!(class, ErrorClass::Policy);
        assert!(
            message.contains("replay"),
            "70 s after first use: {message}"
        );

        let mut edge = fx.spec("act-edge", "press", PRESS);
        edge.iat = fx.now() + 60;
        edge.exp = edge.iat + 60;
        let edge_envelope = fx.forger.input(&edge);
        let post_edge = || fx.send_envelope(&edge_envelope, "act-edge", "press", PRESS.as_bytes());
        assert_applied(&post_edge());
        fx.advance(120);
        let (class, message) = refusal_of(&post_edge());
        assert_eq!(class, ErrorClass::Policy);
        assert!(
            message.contains("replay"),
            "at its last valid second: {message}"
        );

        let mut ahead = fx.spec("act-ahead", "press", PRESS);
        ahead.iat = fx.now() + 61;
        ahead.exp = ahead.iat + 60;
        let (class, message) = refusal_of(&fx.send(&ahead));
        assert_eq!(class, ErrorClass::Policy);
        assert!(message.contains("expired"), "{message}");
    }

    /// An envelope a check refused did not use its nonce up.
    #[test]
    fn a_refused_envelope_does_not_burn_its_nonce() {
        let fx = fx();
        let spec = fx.spec("act-b", "press", PRESS);
        let envelope = fx.forger.input(&spec);
        let wrong = fx.send_envelope(&envelope, "act-b", "press", b"{}");
        assert_policy(&fx, &wrong, "binding_mismatch");
        assert_applied(&fx.send_envelope(&envelope, "act-b", "press", PRESS.as_bytes()));
    }

    /// A repeated `action.id` under a new envelope gets the idempotent ack and no second effect.
    #[test]
    fn a_repeated_action_id_applies_once() {
        let fx = fx();
        let first = fx.spec("act-r", "press", PRESS);
        let mut again = fx.spec("act-r", "press", PRESS);
        again.nonce = nonce(9);
        assert_applied(&fx.send(&first));
        assert_applied(&fx.send(&again));
        assert_eq!(fx.items().len(), 1);
    }

    /// Checks run in the order of the record: each pair below shows the earlier one wins.
    #[test]
    fn the_receipt_order() {
        let fx = fx();
        let spec = fx.spec("act-o", "press", PRESS);
        let good = fx.forger.input(&spec);
        // The signature is checked before the bindings.
        let mut tampered = fx.forger.parts(
            TYPE_INPUT,
            spec.body(fx.forger.kid()).to_string().as_bytes(),
        );
        if let Some(first) = tampered.sig.first_mut() {
            *first ^= 1;
        }
        let answer = fx.send_envelope(&tampered.to_bytes(), "act-other", "choose", b"{}");
        assert_policy(&fx, &answer, "bad_signature");
        // The bindings are checked before the nonce: burn the nonce, then alter the data.
        assert_applied(&fx.send_envelope(&good, "act-o", "press", PRESS.as_bytes()));
        let answer = fx.send_envelope(&good, "act-o", "press", b"{}");
        let (_, message) = refusal_of(&answer);
        assert!(message.contains("binding_mismatch"), "{message}");
        // A bad body is refused before any envelope is read.
        let reply = fx.post("/input", b"not json".to_vec());
        assert_eq!(reply.status, 403);
        assert!(
            reply
                .ack()
                .error
                .is_some_and(|error| error.message.contains("malformed"))
        );
    }

    /// The body is at most 24 KiB, the 16 KiB browser frame plus room for the signed envelope
    /// the daemon wraps it in.
    #[test]
    fn a_body_between_the_frame_cap_and_the_body_cap_is_read() {
        let fx = fx();
        let spec = fx.spec("act-f", "press", PRESS);
        let mut body = input_body(&fx.forger.input(&spec), "act-f", "press", PRESS.as_bytes());
        body.resize(20 * 1024, b' ');
        let reply = fx.post("/input", body);
        assert_eq!(
            reply.status,
            200,
            "{}",
            String::from_utf8_lossy(&reply.body)
        );
        assert_applied(&(reply.status, reply.ack()));
    }

    /// The body is at most 24 KiB; duplicate keys, unknown fields and junk are `malformed`.
    #[test]
    fn the_body_is_bounded_and_strict() {
        let fx = fx();
        let spec = fx.spec("act-s", "press", PRESS);
        let good = input_body(&fx.forger.input(&spec), "act-s", "press", PRESS.as_bytes());
        let mut padded = good.clone();
        padded.resize(24 * 1024 + 1, b' ');
        let big = fx.post("/input", padded);
        assert_eq!(big.status, 413);
        assert_eq!(big.class(), ErrorClass::InvalidInput);
        let text_of = |body: &[u8]| String::from_utf8_lossy(body).into_owned();
        let envelope = text_of(&fx.forger.input(&spec));
        let action = format!(r#""action":{{"id":"act-s","type":"press","data":{PRESS}}}"#);
        for body in [
            format!(r#"{{"envelope":{envelope},{action},{action}}}"#),
            format!(r#"{{"envelope":{envelope},{action},"extra":1}}"#),
            format!(r#"{{"envelope":{envelope}}}"#),
            "[]".to_owned(),
            String::new(),
        ] {
            let reply = fx.post("/input", body.clone().into_bytes());
            assert_eq!(reply.status, 403, "{body}");
            let error = some(reply.ack().error, "an error");
            assert_eq!(error.class, ErrorClass::Policy, "{body}");
            assert!(error.message.contains("malformed"), "{body}");
        }
        assert_eq!(fx.items().len(), 0);
        assert_applied(&fx.send(&spec));
    }

    /// An unbound session has no id to bind an envelope to: 409, and nothing is verified or run.
    #[test]
    fn an_unbound_session_is_a_conflict() {
        let fx = fx_with(&Opts {
            bound: false,
            ..Opts::new()
        });
        let answer = fx.send(&fx.spec("act-u", "press", PRESS));
        let (class, _) = refusal_of(&answer);
        assert_eq!(class, ErrorClass::Conflict);
        assert_eq!(fx.items().len(), 0);
    }
}
