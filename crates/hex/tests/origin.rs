//! The browser-facing origin: the `Host` and fetch-metadata checks every
//! request passes, the headers every response carries, the dual-stack bind,
//! the self-probe and the listener's limits.
//!
//! The checks and headers are driven in process through `origin::checked`,
//! the function every module applies to its own router, with a handler that
//! counts how often a request got through. The bind, the self-probe and the
//! limits run against real sockets. A refusal always leaves the count where
//! it was: a refused request never reaches a handler.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::HeaderMap;
use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, COOKIE, HOST};
use axum::response::{IntoResponse, Response};
use hex::gate_daemon::origin::{
    self, BindError, ConfiguredHosts, Credentials, Limits, NoCredentials, PROBE_INTERVAL,
    ProbeVerdict, WS_SLOW_CONSUMER,
};
use hex::gate_daemon::state::{Config, GateState, HostMode, StaticConfig};
use hex_testkit::gate::sha256_hex;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tower::ServiceExt;

const PORT: u16 = 7741;
const GATE: &str = "hex-gate.localhost:7741";
const LOCAL: &str = "localhost:7741";
const FORWARD: &str = "forward.example:9000";
const SESSION_A: &str = "s-01abc.hex-gate.localhost:7741";
const SESSION_B: &str = "s-02def.hex-gate.localhost:7741";

/// The longest a test waits for something that must happen. It bounds a hang,
/// never an assertion about speed.
const GUARD: Duration = Duration::from_secs(10);

/// How long a test waits before it calls an answer "not given". A slow
/// machine can only make this pass, never fail.
const SILENCE: Duration = Duration::from_millis(300);

/// `Result::expect` for helpers: clippy allows it only inside test functions.
fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

fn own(host: &str) -> String {
    format!("http://{host}")
}

fn csp(host: &str) -> String {
    format!(
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
         font-src 'self'; connect-src 'self' ws://{host}; base-uri 'none'; form-action 'none'; \
         frame-ancestors 'none'; require-trusted-types-for 'script'; trusted-types hex-morph"
    )
}

fn state(port: u16) -> Arc<GateState> {
    let config: Arc<dyn Config> = Arc::new(StaticConfig {
        port,
        host_mode: HostMode::Auto,
        allowed_hosts: vec![FORWARD.to_owned()],
    });
    let mut state = GateState::unwired();
    state.hosts = Arc::new(ConfiguredHosts::new(Arc::clone(&config)));
    state.config = config;
    Arc::new(state)
}

/// Cookie values are made at run time, one per label.
fn cookie_value(label: &str) -> String {
    sha256_hex(format!("hex-gate.origin.test\0{label}").as_bytes())
}

/// The stored credentials of the test: a value is live when the cookie of
/// that name was minted with the label the test gave it.
struct Live(Vec<(&'static str, String)>);

impl Credentials for Live {
    fn is_live(&self, name: &str, value: &str) -> bool {
        self.0.iter().any(|(n, v)| *n == name && v == value)
    }
}

// ---------------------------------------------------------------------
// The in-process harness
// ---------------------------------------------------------------------

async fn handler(State(hits): State<Arc<AtomicUsize>>, request: Request) -> Response {
    hits.fetch_add(1, Ordering::SeqCst);
    let cookies: Vec<String> = request
        .headers()
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .map(str::to_owned)
        .collect();
    match request.uri().path() {
        "/page" => (
            [
                (CONTENT_TYPE, "text/html; charset=utf-8"),
                (CONTENT_SECURITY_POLICY, "default-src *"),
            ],
            "<p>page</p>",
        )
            .into_response(),
        "/sandboxed" => (
            [
                (CONTENT_TYPE, "application/json"),
                (CONTENT_SECURITY_POLICY, "sandbox"),
            ],
            "{}",
        )
            .into_response(),
        path if path.starts_with("/assets/") => (
            [(CACHE_CONTROL, "public, max-age=31536000, immutable")],
            "asset",
        )
            .into_response(),
        _ => axum::Json(json!({ "cookies": cookies })).into_response(),
    }
}

fn inner(hits: &Arc<AtomicUsize>) -> Router {
    Router::new().fallback(handler).with_state(Arc::clone(hits))
}

struct Req {
    method: &'static str,
    hosts: Vec<String>,
    path: String,
    headers: Vec<(String, String)>,
    body: usize,
}

impl Req {
    fn new(method: &'static str, host: &str, path: &str) -> Self {
        Self {
            method,
            hosts: vec![host.to_owned()],
            path: path.to_owned(),
            headers: Vec::new(),
            body: 0,
        }
    }

    fn get(host: &str, path: &str) -> Self {
        Self::new("GET", host, path)
    }

    fn post(host: &str, path: &str) -> Self {
        Self::new("POST", host, path)
    }

    fn h(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    fn opt(self, name: &str, value: Option<&str>) -> Self {
        match value {
            Some(value) => self.h(name, value),
            None => self,
        }
    }

    fn no_host(mut self) -> Self {
        self.hosts.clear();
        self
    }

    fn also_host(mut self, host: &str) -> Self {
        self.hosts.push(host.to_owned());
        self
    }

    fn body(mut self, bytes: usize) -> Self {
        self.body = bytes;
        self
    }

    /// The `Origin`, `Sec-Fetch-Site` and `Sec-Fetch-Mode` a browser sends.
    fn fetch(self, origin: Option<&str>, site: Option<&str>, mode: Option<&str>) -> Self {
        self.opt("origin", origin)
            .opt("sec-fetch-site", site)
            .opt("sec-fetch-mode", mode)
    }

    /// What the page of this very host sends.
    fn same_origin(self) -> Self {
        let origin = own(self.hosts.first().map_or("", String::as_str));
        self.fetch(Some(&origin), Some("same-origin"), Some("cors"))
    }

    fn upgrade(self) -> Self {
        self.h("upgrade", "websocket")
            .h("connection", "Upgrade")
            .h("sec-websocket-version", "13")
            .h("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")
    }
}

struct Reply {
    status: u16,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    fn all(&self, name: &str) -> Vec<String> {
        self.headers
            .get_all(name)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .map(str::to_owned)
            .collect()
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

struct Shell {
    app: Router,
    hits: Arc<AtomicUsize>,
}

impl Shell {
    fn new() -> Self {
        Self::with(Arc::new(NoCredentials))
    }

    fn with(credentials: Arc<dyn Credentials>) -> Self {
        let hits = Arc::new(AtomicUsize::new(0));
        let app = origin::checked(inner(&hits), &state(PORT), credentials);
        Self { app, hits }
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }

    async fn send(&self, req: Req) -> Reply {
        send(&self.app, req).await
    }

    /// Sends `req` and asserts it reached the handler (`true`) or was
    /// refused with 403 before it (`false`).
    async fn expect(&self, req: Req, admitted: bool, what: &str) {
        let before = self.hits();
        let reply = self.send(req).await;
        if admitted {
            assert_eq!(reply.status, 200, "{what}");
            assert_eq!(self.hits(), before + 1, "{what}");
        } else {
            assert_eq!(reply.status, 403, "{what}");
            assert_eq!(
                self.hits(),
                before,
                "{what}: a refusal never reaches a handler"
            );
        }
    }
}

async fn send(app: &Router, req: Req) -> Reply {
    let mut builder = Request::builder().method(req.method).uri(&req.path);
    for host in &req.hosts {
        builder = builder.header(HOST, host.as_str());
    }
    for (name, value) in &req.headers {
        builder = builder.header(name.as_str(), value.as_str());
    }
    let request = ok(builder.body(Body::from(vec![b'x'; req.body])), "a request");
    let Ok(response) = app.clone().oneshot(request).await;
    let (parts, body) = response.into_parts();
    let body = ok(body.collect().await, "a body").to_bytes().to_vec();
    Reply {
        status: parts.status.as_u16(),
        headers: parts.headers,
        body,
    }
}

// ---------------------------------------------------------------------
// Host
// ---------------------------------------------------------------------

/// Each origin answers to its own `Host` at the configured port and to no
/// other spelling of it.
#[tokio::test]
async fn exact_host_per_host_form() {
    let shell = Shell::new();
    for host in [GATE, LOCAL, FORWARD, SESSION_A, SESSION_B] {
        shell
            .expect(Req::get(host, "/"), true, &format!("{host} is served"))
            .await;
    }
    for host in [
        "hex-gate.localhost",
        "hex-gate.localhost:7742",
        "hex-gate.localhost:07741",
        "hex-gate.localhost.:7741",
        "hex-gate.localhost:7741.",
        "xhex-gate.localhost:7741",
        "evil@hex-gate.localhost:7741",
        "hex-gate.localhost:7741@evil.example",
        "hex-gate.localhost.evil.example:7741",
        "localhost",
        "localhost:7742",
        "localhost.evil.example:7741",
        "forward.example",
        "forward.example:9001",
        "s-.hex-gate.localhost:7741",
        "s-a.b.hex-gate.localhost:7741",
        "s-A_b.hex-gate.localhost:7741",
        "s-01abc.hex-gate.localhost",
        "s-01abc.hex-gate.localhost:7742",
        "127.0.0.1:7741",
        "[::1]:7741",
        "0.0.0.0:7741",
        "",
    ] {
        shell
            .expect(Req::get(host, "/"), false, &format!("{host:?} is refused"))
            .await;
    }
    shell
        .expect(Req::get(GATE, "/").no_host(), false, "no Host")
        .await;
    shell
        .expect(
            Req::get(GATE, "/").also_host(GATE),
            false,
            "two Host headers",
        )
        .await;
    shell
        .expect(
            Req::get(GATE, "/").also_host("evil.example:7741"),
            false,
            "a second, foreign Host",
        )
        .await;
}

/// A page that rebinds a name to the daemon's port sends its own name as
/// `Host`; every method and every upgrade is refused before a handler, even
/// with an `Origin` that matches the rebound name.
#[tokio::test]
async fn dns_rebinding_host_refused() {
    let shell = Shell::new();
    for host in [
        "evil.example:7741",
        "evil.example",
        "hex-gate.localhost.evil.example:7741",
        "s-01abc.hex-gate.localhost.evil.example:7741",
        "localhost.evil.example:7741",
        "127.0.0.1:7741",
        "192.168.1.20:7741",
    ] {
        let rebound = own(host);
        for req in [
            Req::get(host, "/"),
            Req::get(host, "/").fetch(None, Some("same-origin"), Some("navigate")),
            Req::post(host, "/api/v1/consent").fetch(
                Some(&rebound),
                Some("same-origin"),
                Some("cors"),
            ),
            Req::post(host, "/pair").fetch(Some("null"), Some("cross-site"), Some("navigate")),
            Req::get(host, "/ws/v1")
                .fetch(Some(&rebound), Some("same-origin"), Some("websocket"))
                .upgrade(),
        ] {
            let what = format!("{host} {} {}", req.method, req.path);
            shell.expect(req, false, &what).await;
        }
    }
}

// ---------------------------------------------------------------------
// Origin and fetch metadata
// ---------------------------------------------------------------------

/// A state-changing request or an upgrade is admitted only with the request's
/// own origin and `Sec-Fetch-Site: same-origin`, on the gate hosts and on
/// every session host.
#[tokio::test]
async fn cross_site_state_change_refused() {
    let shell = Shell::new();
    for host in [GATE, LOCAL, FORWARD, SESSION_A] {
        let path = if host == SESSION_A {
            "/r/page"
        } else {
            "/api/v1/consent"
        };
        let ws = "/ws/v1";
        let own_origin = own(host);
        let near_misses = [
            format!("https://{host}"),
            format!("{own_origin}/"),
            format!("http://evil.{host}"),
            own(&host.replace(":7741", ":7742").replace(":9000", ":9001")),
            own(SESSION_B),
            own(GATE),
            own(LOCAL),
            "https://evil.example".to_owned(),
        ];
        let mut origins: Vec<Option<&str>> = vec![Some(&own_origin), None, Some("null")];
        origins.extend(near_misses.iter().map(|origin| Some(origin.as_str())));
        let sites = [
            Some("same-origin"),
            None,
            Some("same-site"),
            Some("cross-site"),
            Some("none"),
        ];
        for origin in &origins {
            for site in sites {
                let admitted = *origin == Some(own_origin.as_str()) && site == Some("same-origin");
                for method in ["POST", "PUT", "PATCH", "DELETE"] {
                    let what = format!("{method} {host}{path} origin={origin:?} site={site:?}");
                    shell
                        .expect(
                            Req::new(method, host, path).fetch(*origin, site, Some("cors")),
                            admitted,
                            &what,
                        )
                        .await;
                }
                let what = format!("upgrade {host}{ws} origin={origin:?} site={site:?}");
                shell
                    .expect(
                        Req::get(host, ws)
                            .fetch(*origin, site, Some("websocket"))
                            .upgrade(),
                        admitted,
                        &what,
                    )
                    .await;
            }
        }
    }
}

/// A navigation to a gate page may come from the page itself, a sibling or
/// the address bar; another site's link is refused. A client that sends no
/// fetch metadata reads, and the credential still decides.
#[tokio::test]
async fn gate_navigations_follow_the_fetch_site() {
    let shell = Shell::new();
    for host in [GATE, LOCAL, FORWARD] {
        for (site, admitted) in [
            (Some("same-origin"), true),
            (Some("same-site"), true),
            (Some("none"), true),
            (None, true),
            (Some("cross-site"), false),
        ] {
            let what = format!("GET {host} site={site:?}");
            shell
                .expect(
                    Req::get(host, "/").fetch(None, site, Some("navigate")),
                    admitted,
                    &what,
                )
                .await;
        }
    }
}

/// The file page's `POST /pair` carries `Origin: null`; it is admitted with
/// `cross-site` or `none` and `navigate`, on each gate host, and with the
/// page's own origin under the strict rule.
#[tokio::test]
async fn pair_null_origin_admitted_only_from_a_navigation() {
    let shell = Shell::new();
    for host in [GATE, LOCAL, FORWARD] {
        for site in ["cross-site", "none"] {
            let what = format!("POST {host}/pair null {site} navigate");
            shell
                .expect(
                    Req::post(host, "/pair").fetch(Some("null"), Some(site), Some("navigate")),
                    true,
                    &what,
                )
                .await;
        }
        // The manual page of the gate itself posts from its own origin.
        let what = format!("POST {host}/pair from the manual page");
        shell
            .expect(Req::post(host, "/pair").same_origin(), true, &what)
            .await;
    }
}

/// `Origin: null` on `POST /pair` without `Sec-Fetch-Mode: navigate`, with
/// another mode, or with the wrong `Sec-Fetch-Site`, is refused like any
/// failed origin check; so is the exception on any other route or method.
#[tokio::test]
async fn pair_null_origin_without_navigate_refused() {
    let shell = Shell::new();
    for host in [GATE, LOCAL, FORWARD] {
        for site in ["cross-site", "none"] {
            for mode in [
                None,
                Some(""),
                Some("cors"),
                Some("no-cors"),
                Some("same-origin"),
                Some("websocket"),
                Some("nested-navigate"),
            ] {
                let what = format!("POST {host}/pair null {site} mode={mode:?}");
                shell
                    .expect(
                        Req::post(host, "/pair").fetch(Some("null"), Some(site), mode),
                        false,
                        &what,
                    )
                    .await;
            }
        }
        for site in [Some("same-origin"), Some("same-site"), None] {
            let what = format!("POST {host}/pair null site={site:?} navigate");
            shell
                .expect(
                    Req::post(host, "/pair").fetch(Some("null"), site, Some("navigate")),
                    false,
                    &what,
                )
                .await;
        }
        for origin in [
            None,
            Some("https://evil.example"),
            Some("http://s-x.hex-gate.localhost:7741"),
        ] {
            let what = format!("POST {host}/pair origin={origin:?} cross-site navigate");
            shell
                .expect(
                    Req::post(host, "/pair").fetch(origin, Some("cross-site"), Some("navigate")),
                    false,
                    &what,
                )
                .await;
        }
        for path in [
            "/pair/finish",
            "/pair/request",
            "/pair/renew",
            "/api/v1/repair",
            "/api/v1/enter",
            "/api/v1/consent",
        ] {
            let what = format!("POST {host}{path} null cross-site navigate");
            shell
                .expect(
                    Req::post(host, path).fetch(Some("null"), Some("cross-site"), Some("navigate")),
                    false,
                    &what,
                )
                .await;
        }
        for method in ["PUT", "PATCH", "DELETE"] {
            let what = format!("{method} {host}/pair null cross-site navigate");
            shell
                .expect(
                    Req::new(method, host, "/pair").fetch(
                        Some("null"),
                        Some("cross-site"),
                        Some("navigate"),
                    ),
                    false,
                    &what,
                )
                .await;
        }
    }
    // A session host serves no pairing: the exception is the gate's alone.
    shell
        .expect(
            Req::post(SESSION_A, "/pair").fetch(Some("null"), Some("cross-site"), Some("navigate")),
            false,
            "POST /pair on a session host",
        )
        .await;
}

/// A page on a session origin posts to the gate host with `no-cors`. Each
/// engine sends its own header form (Chromium keeps the session origin and
/// `same-site`; Firefox and `WebKit` send `null`, `WebKit` as `cross-site` on
/// the Safari `localhost` branch), and none of them gets through.
#[tokio::test]
async fn session_origin_no_cors_pair_refused() {
    let shell = Shell::new();
    let session = own(SESSION_A);
    let rows: [(&str, &str, &str, &str, &str); 5] = [
        ("chromium no-cors", GATE, &session, "same-site", "no-cors"),
        ("chromium cors", GATE, &session, "same-site", "cors"),
        ("firefox no-cors", GATE, "null", "same-site", "no-cors"),
        (
            "webkit no-cors on localhost",
            LOCAL,
            "null",
            "cross-site",
            "no-cors",
        ),
        (
            "webkit cors on localhost",
            LOCAL,
            &session,
            "cross-site",
            "cors",
        ),
    ];
    for (engine, host, origin, site, mode) in rows {
        for path in ["/pair", "/api/v1/repair", "/pair/finish", "/api/v1/enter"] {
            let what = format!("{engine} POST {host}{path}");
            shell
                .expect(
                    Req::post(host, path).fetch(Some(origin), Some(site), Some(mode)),
                    false,
                    &what,
                )
                .await;
        }
    }
}

/// An upgrade from a sibling session host is refused on a session host and on
/// the gate host, with `Sec-Fetch-Site: same-site` (Firefox, `WebKit`) and
/// without it (Chromium); the page's own origin is admitted.
#[tokio::test]
async fn sibling_session_upgrade_refused() {
    let shell = Shell::new();
    let sibling = own(SESSION_B);
    for target in [SESSION_A, GATE] {
        for site in [Some("same-site"), None, Some("cross-site")] {
            let what = format!("upgrade to {target} from a sibling, site={site:?}");
            shell
                .expect(
                    Req::get(target, "/ws/v1")
                        .fetch(Some(&sibling), site, Some("websocket"))
                        .upgrade(),
                    false,
                    &what,
                )
                .await;
        }
    }
    shell
        .expect(
            Req::get(SESSION_A, "/ws/v1")
                .fetch(
                    Some(&own(SESSION_A)),
                    Some("same-origin"),
                    Some("websocket"),
                )
                .upgrade(),
            true,
            "the session page's own upgrade",
        )
        .await;
}

// ---------------------------------------------------------------------
// Cookies
// ---------------------------------------------------------------------

fn expiries(reply: &Reply, name: &str) -> Vec<String> {
    reply
        .all("set-cookie")
        .into_iter()
        .filter(|line| line.starts_with(&format!("{name}=")))
        .collect()
}

fn is_domain_expiry(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.contains("max-age=0")
        && lower.contains("domain=hex-gate.localhost")
        && lower.contains("path=/")
}

fn cookie_pairs(reply: &Reply) -> Vec<(String, String)> {
    reply
        .json()
        .get("cookies")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect()
}

fn credentials() -> (Shell, String, String) {
    let gate = cookie_value("gate");
    let session = cookie_value("session");
    let shell = Shell::with(Arc::new(Live(vec![
        ("hex_gate", gate.clone()),
        ("hex_gs", session.clone()),
    ])));
    (shell, gate, session)
}

/// A sibling host can set a `Domain=hex-gate.localhost` cookie of the same
/// name. With two values of one name the request goes on only if one matches
/// the stored hash, the handler sees that one, and the reply expires the
/// others for the whole domain.
#[tokio::test]
async fn duplicate_cookie_with_a_match_goes_on_with_that_one() {
    let (shell, good, _) = credentials();
    let planted = cookie_value("planted");
    for (host, name) in [
        (GATE, "hex_gate"),
        (LOCAL, "hex_gate"),
        (SESSION_A, "hex_gs"),
    ] {
        let value = if name == "hex_gs" {
            cookie_value("session")
        } else {
            good.clone()
        };
        for order in [
            format!("{name}={planted}; {name}={value}; theme=dark"),
            format!("{name}={value}; {name}={planted}; theme=dark"),
        ] {
            let reply = shell.send(Req::get(host, "/").h("cookie", &order)).await;
            assert_eq!(reply.status, 200, "{host}: {order}");
            let pairs = cookie_pairs(&reply);
            let named: Vec<_> = pairs.iter().filter(|(n, _)| n == name).collect();
            assert_eq!(named.len(), 1, "{host}: one {name} reaches the handler");
            assert_eq!(named[0].1, value, "{host}: the matching one");
            assert!(
                pairs.contains(&("theme".to_owned(), "dark".to_owned())),
                "{host}"
            );
            let lines = expiries(&reply, name);
            assert!(
                !lines.is_empty() && lines.iter().all(|line| is_domain_expiry(line)),
                "{host}: {lines:?}"
            );
        }
        // Two `Cookie` headers carry the same rule.
        let reply = shell
            .send(
                Req::get(host, "/")
                    .h("cookie", &format!("{name}={planted}"))
                    .h("cookie", &format!("{name}={value}")),
            )
            .await;
        assert_eq!(reply.status, 200, "{host}: two headers");
        let pairs = cookie_pairs(&reply);
        assert_eq!(pairs.iter().filter(|(n, _)| n == name).count(), 1, "{host}");
        assert!(!expiries(&reply, name).is_empty(), "{host}");
        // Two copies of the live value are one value.
        let reply = shell
            .send(Req::get(host, "/").h("cookie", &format!("{name}={value}; {name}={value}")))
            .await;
        assert_eq!(reply.status, 200, "{host}: the same value twice");
    }
}

/// Two values of one name and none stored is a 401 that never reaches a
/// handler, and the reply still expires the planted cookie so the next
/// request starts clean.
#[tokio::test]
async fn duplicate_cookie_without_a_match_is_unauthorized() {
    let (shell, _, _) = credentials();
    let (one, two) = (cookie_value("planted-1"), cookie_value("planted-2"));
    for (host, name) in [
        (GATE, "hex_gate"),
        (LOCAL, "hex_gate"),
        (SESSION_A, "hex_gs"),
    ] {
        let before = shell.hits();
        let reply = shell
            .send(Req::get(host, "/").h("cookie", &format!("{name}={one}; {name}={two}")))
            .await;
        assert_eq!(reply.status, 401, "{host}");
        assert_eq!(reply.json()["error"]["class"], "unauthorized", "{host}");
        assert_eq!(shell.hits(), before, "{host}: refused before the handler");
        let lines = expiries(&reply, name);
        assert!(
            !lines.is_empty() && lines.iter().all(|line| is_domain_expiry(line)),
            "{host}: {lines:?}"
        );
        let text = String::from_utf8_lossy(&reply.body).into_owned();
        assert!(
            !text.contains(&one) && !text.contains(&two),
            "{host}: no value is echoed"
        );
    }
}

/// One cookie of a name is the module's to judge: the shell neither expires
/// nor rewrites it.
#[tokio::test]
async fn a_single_cookie_passes_untouched() {
    let (shell, good, _) = credentials();
    let stale = cookie_value("stale");
    for value in [&good, &stale] {
        let reply = shell
            .send(Req::get(GATE, "/").h("cookie", &format!("hex_gate={value}; theme=dark")))
            .await;
        assert_eq!(reply.status, 200);
        assert_eq!(expiries(&reply, "hex_gate"), Vec::<String>::new());
        let pairs = cookie_pairs(&reply);
        assert!(pairs.contains(&("hex_gate".to_owned(), value.clone())));
    }
}

// ---------------------------------------------------------------------
// Headers
// ---------------------------------------------------------------------

fn assert_every_response_headers(reply: &Reply, what: &str) {
    assert_eq!(
        reply.header("x-content-type-options"),
        Some("nosniff"),
        "{what}"
    );
    assert_eq!(
        reply.header("cross-origin-resource-policy"),
        Some("same-origin"),
        "{what}"
    );
    assert_eq!(
        reply.header("referrer-policy"),
        Some("no-referrer"),
        "{what}"
    );
}

/// Every response carries the four headers, on every host form and on a
/// refusal too; hashed assets alone may be cached.
#[tokio::test]
async fn every_response_carries_the_headers() {
    let (shell, _, _) = credentials();
    for host in [GATE, LOCAL, FORWARD, SESSION_A] {
        let ok = shell.send(Req::get(host, "/")).await;
        assert_eq!(ok.status, 200, "{host}");
        assert_every_response_headers(&ok, host);
        assert_eq!(ok.header("cache-control"), Some("no-store"), "{host}");

        let foreign = shell
            .send(Req::post(host, "/api/v1/consent").fetch(
                Some("https://evil.example"),
                Some("cross-site"),
                Some("cors"),
            ))
            .await;
        assert_eq!(foreign.status, 403, "{host}");
        assert_every_response_headers(&foreign, &format!("{host} refusal"));
        assert_eq!(foreign.header("cache-control"), Some("no-store"), "{host}");

        let cookies = shell
            .send(Req::get(host, "/").h("cookie", "hex_gate=a; hex_gate=b; hex_gs=a; hex_gs=b"))
            .await;
        assert_eq!(cookies.status, 401, "{host}");
        assert_every_response_headers(&cookies, &format!("{host} 401"));
        assert_eq!(cookies.header("cache-control"), Some("no-store"), "{host}");
    }
    let rebound = shell.send(Req::get("evil.example:7741", "/")).await;
    assert_eq!(rebound.status, 403);
    assert_every_response_headers(&rebound, "a refused Host");
    assert_eq!(rebound.header("cache-control"), Some("no-store"));
    let unhosted = shell.send(Req::get(GATE, "/").no_host()).await;
    assert_eq!(unhosted.status, 403);
    assert_every_response_headers(&unhosted, "no Host");

    let asset = shell.send(Req::get(GATE, "/assets/abc123/app.js")).await;
    assert_eq!(asset.status, 200);
    assert_every_response_headers(&asset, "an asset");
    assert_eq!(
        asset.header("cache-control"),
        Some("public, max-age=31536000, immutable")
    );
}

/// An HTML response carries the policy built for the host it was served on,
/// replacing any the handler set, with the opener and framing headers.
#[tokio::test]
async fn csp_per_host() {
    let shell = Shell::new();
    for host in [GATE, LOCAL, FORWARD, SESSION_A, SESSION_B] {
        let reply = shell.send(Req::get(host, "/page")).await;
        assert_eq!(reply.status, 200, "{host}");
        assert_eq!(
            reply.all("content-security-policy"),
            vec![csp(host)],
            "{host}"
        );
        assert_eq!(
            reply.header("cross-origin-opener-policy"),
            Some("same-origin"),
            "{host}"
        );
        assert_eq!(reply.header("x-frame-options"), Some("DENY"), "{host}");
        assert_every_response_headers(&reply, host);
    }
}

/// A response that is not HTML gets none of the page headers, and a policy a
/// non-HTML response brought itself (a session's `sandbox`) passes.
#[tokio::test]
async fn page_headers_are_for_html_only() {
    let shell = Shell::new();
    for host in [GATE, SESSION_A] {
        let data = shell.send(Req::get(host, "/")).await;
        assert_eq!(data.status, 200, "{host}");
        assert!(data.header("content-security-policy").is_none(), "{host}");
        assert!(
            data.header("cross-origin-opener-policy").is_none(),
            "{host}"
        );
        assert!(data.header("x-frame-options").is_none(), "{host}");

        let sandboxed = shell.send(Req::get(host, "/sandboxed")).await;
        assert_eq!(
            sandboxed.all("content-security-policy"),
            vec!["sandbox"],
            "{host}"
        );
        assert_every_response_headers(&sandboxed, host);
    }
    let refusal = shell.send(Req::get("evil.example:7741", "/")).await;
    assert!(refusal.header("content-security-policy").is_none());
}

/// A refusal is C-3073's `error` object, in JSON for a client that accepts
/// it.
#[tokio::test]
async fn a_refusal_is_the_error_object() {
    let (shell, _, _) = credentials();
    let refused = [
        shell
            .send(
                Req::post(GATE, "/api/v1/consent")
                    .fetch(
                        Some("https://evil.example"),
                        Some("cross-site"),
                        Some("cors"),
                    )
                    .h("accept", "application/json"),
            )
            .await,
        shell
            .send(Req::get("evil.example:7741", "/").h("accept", "application/json"))
            .await,
        shell
            .send(
                Req::get(GATE, "/")
                    .h("cookie", "hex_gate=a; hex_gate=b")
                    .h("accept", "application/json"),
            )
            .await,
    ];
    for reply in refused {
        assert!(
            reply
                .header("content-type")
                .is_some_and(|value| value.starts_with("application/json")),
            "{}",
            reply.status
        );
        let error = &reply.json()["error"];
        assert!(
            error["class"]
                .as_str()
                .is_some_and(|class| !class.is_empty()),
            "{error}"
        );
        assert_eq!(error["retryable"], false, "{error}");
        assert!(error["message"].as_str().is_some(), "{error}");
    }
}

/// A gate API reads at most 16 KiB of body: one byte more is refused by its
/// declared length, before the handler.
#[tokio::test]
async fn a_body_over_16_kib_is_refused_on_a_gate_api() {
    let shell = Shell::new();
    for path in ["/api/v1/consent", "/api/v1/enter", "/pair/finish"] {
        let limit = 16 * 1024;
        let at = shell
            .send(
                Req::post(GATE, path)
                    .same_origin()
                    .h("content-length", &limit.to_string())
                    .body(limit),
            )
            .await;
        assert_eq!(at.status, 200, "{path} at the limit");
        let before = shell.hits();
        let over = shell
            .send(
                Req::post(GATE, path)
                    .same_origin()
                    .h("content-length", &(limit + 1).to_string())
                    .body(limit + 1),
            )
            .await;
        assert_eq!(over.status, 413, "{path} over the limit");
        assert_eq!(shell.hits(), before, "{path}");
    }
}

// ---------------------------------------------------------------------
// The shell around the dispatch
// ---------------------------------------------------------------------

/// `origin::app` is the dispatch of the modules behind the shell: a refusal
/// comes before any module answers, and the answers carry the headers.
#[tokio::test]
async fn the_shell_wraps_every_module_route() {
    let app = origin::app(&state(PORT), Arc::new(NoCredentials));
    let reply = send(&app, Req::get(GATE, "/nowhere")).await;
    assert_eq!(reply.status, 404);
    assert_every_response_headers(&reply, "a gate 404");

    let reply = send(&app, Req::get("evil.example:7741", "/pair")).await;
    assert_eq!(reply.status, 403);
    assert_every_response_headers(&reply, "an unknown host");

    for (host, method, path) in [
        (GATE, "POST", "/pair"),
        (GATE, "POST", "/pair/finish"),
        (GATE, "POST", "/api/v1/consent"),
        (LOCAL, "POST", "/api/v1/enter"),
        (SESSION_A, "POST", "/r/anything"),
        (SESSION_A, "POST", "/_gate/enter"),
    ] {
        let reply = send(
            &app,
            Req::new(method, host, path).fetch(Some("null"), Some("cross-site"), Some("no-cors")),
        )
        .await;
        assert_eq!(reply.status, 403, "{method} {host}{path}");
        assert_every_response_headers(&reply, path);
    }
    let reply = send(
        &app,
        Req::get(SESSION_A, "/ws/v1")
            .fetch(Some(&own(SESSION_B)), Some("same-site"), Some("websocket"))
            .upgrade(),
    )
    .await;
    assert_eq!(
        reply.status, 403,
        "a sibling's upgrade through the dispatch"
    );
}

/// The self-probe route answers a per-start value computed from the nonce it
/// was asked with, never the nonce itself.
#[tokio::test]
async fn the_probe_route_answers_without_echoing() {
    let app = origin::app(&state(PORT), Arc::new(NoCredentials));
    let first = send(&app, Req::get(GATE, "/_gate/probe?n=aaaaaaaaaaaaaaaa")).await;
    assert_eq!(first.status, 200);
    let body = String::from_utf8_lossy(&first.body).into_owned();
    assert!(
        !body.is_empty() && !body.contains("aaaaaaaaaaaaaaaa"),
        "{body}"
    );
    let again = send(&app, Req::get(GATE, "/_gate/probe?n=aaaaaaaaaaaaaaaa")).await;
    assert_eq!(again.body, first.body);
    let other = send(&app, Req::get(GATE, "/_gate/probe?n=bbbbbbbbbbbbbbbb")).await;
    assert_ne!(other.body, first.body);
    let missing = send(&app, Req::get(GATE, "/_gate/probe")).await;
    assert_eq!(missing.status, 400);
}

// ---------------------------------------------------------------------
// Assets
// ---------------------------------------------------------------------

/// A hashed asset URL answers with the embedded bytes, their content type,
/// `nosniff` and the immutable cache header, on every gate-side host.
#[tokio::test]
async fn a_hashed_asset_url_is_served_with_its_headers() {
    let app = origin::app(&state(PORT), Arc::new(NoCredentials));
    for (file, content_type) in [
        ("hex.js", "text/javascript"),
        ("hex.css", "text/css"),
        ("glyphs.svg", "image/svg+xml"),
    ] {
        let url = hex_ui::asset_url(file).expect("an embedded asset");
        let embedded = hex_ui::Assets::get(file).expect("its bytes");
        for host in [GATE, LOCAL, FORWARD] {
            let reply = send(&app, Req::get(host, &url)).await;
            assert_eq!(reply.status, 200, "{host}{url}");
            assert_eq!(reply.header("content-type"), Some(content_type), "{url}");
            assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
            assert_eq!(
                reply.header("cache-control"),
                Some("public, max-age=31536000, immutable"),
                "{url}"
            );
            assert_eq!(reply.body, embedded.data.as_ref(), "{url}");
        }
    }
}

/// A path that is not the current hashed URL of an embedded file is a 404
/// that may not be cached.
#[tokio::test]
async fn an_unknown_or_stale_asset_path_is_not_found() {
    let app = origin::app(&state(PORT), Arc::new(NoCredentials));
    for path in [
        "/assets/hex.js",
        "/assets/",
        "/assets/0123456789abcdef/missing.js",
        "/assets/0123456789abcdef/../hex.js",
        "/assets/0000000000000000/hex.js",
    ] {
        let reply = send(&app, Req::get(GATE, path)).await;
        assert_eq!(reply.status, 404, "{path}");
        assert_eq!(reply.header("cache-control"), Some("no-store"), "{path}");
        assert_every_response_headers(&reply, path);
    }
}

/// The assets belong to the gate host: a session host never serves them.
#[tokio::test]
async fn a_session_host_never_serves_an_asset() {
    let app = origin::app(&state(PORT), Arc::new(NoCredentials));
    let url = hex_ui::asset_url("hex.js").expect("an embedded asset");
    let embedded = hex_ui::Assets::get("hex.js").expect("its bytes");
    for host in [SESSION_A, SESSION_B] {
        let reply = send(&app, Req::get(host, &url)).await;
        assert_ne!(reply.status, 200, "{host}");
        assert_ne!(reply.body, embedded.data.as_ref(), "{host}");
        assert_ne!(
            reply.header("cache-control"),
            Some("public, max-age=31536000, immutable"),
            "{host}"
        );
    }
}

// ---------------------------------------------------------------------
// Bind
// ---------------------------------------------------------------------

fn free_port() -> u16 {
    let held = ok(
        std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)),
        "a free port",
    );
    ok(held.local_addr(), "its address").port()
}

fn has_ipv6_loopback() -> bool {
    std::net::TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).is_ok()
}

/// Binds a port nobody holds; a port taken between the probe and the bind is
/// tried again.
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

fn squat(addr: impl Into<SocketAddr>) -> std::net::TcpListener {
    ok(
        std::net::TcpListener::bind(addr.into()),
        "the squatter binds",
    )
}

#[tokio::test]
async fn bind_takes_both_loopback_families() {
    let (listeners, port) = bind_any().await;
    let mut want = vec![SocketAddr::from((Ipv4Addr::LOCALHOST, port))];
    if has_ipv6_loopback() {
        want.push(SocketAddr::from((Ipv6Addr::LOCALHOST, port)));
    } else {
        eprintln!("note: no ::1 on this host, the IPv4 listener alone is expected");
    }
    assert_eq!(listeners.addrs(), want);
    assert!(
        listeners.addrs().iter().all(|addr| addr.ip().is_loopback()),
        "no address but loopback"
    );
}

#[tokio::test]
async fn port_in_use_by_ipv4_alone_is_refused() {
    let squatter = squat((Ipv4Addr::LOCALHOST, 0));
    let port = squatter.local_addr().expect("addr").port();
    let error = origin::bind(port).await.expect_err("the port is held");
    assert!(
        matches!(error, BindError::PortInUse { port: p } if p == port),
        "{error}"
    );
    assert_eq!(error.slug(), "port_in_use");
    assert!(error.to_string().contains(&port.to_string()), "{error}");
    if has_ipv6_loopback() {
        // The failed bind keeps nothing: `::1` on the same port is free again.
        drop(squat((Ipv6Addr::LOCALHOST, port)));
    }
}

#[tokio::test]
async fn port_in_use_by_ipv6_alone_is_refused() {
    if !has_ipv6_loopback() {
        eprintln!("skipped: no ::1 on this host, a squatter cannot hold the IPv6 family alone");
        return;
    }
    let squatter = squat((Ipv6Addr::LOCALHOST, 0));
    let port = squatter.local_addr().expect("addr").port();
    let error = origin::bind(port).await.expect_err("the port is held");
    assert!(
        matches!(error, BindError::PortInUse { port: p } if p == port),
        "{error}"
    );
    assert_eq!(error.slug(), "port_in_use");
    // The failed bind keeps nothing: `127.0.0.1` on the same port is free again.
    drop(squat((Ipv4Addr::LOCALHOST, port)));
}

#[tokio::test]
async fn port_in_use_by_both_families_is_refused() {
    if !has_ipv6_loopback() {
        eprintln!("skipped: no ::1 on this host, only the IPv4 case exists");
        return;
    }
    for _ in 0..8 {
        let v4 = squat((Ipv4Addr::LOCALHOST, 0));
        let port = v4.local_addr().expect("addr").port();
        let Ok(_v6) = std::net::TcpListener::bind((Ipv6Addr::LOCALHOST, port)) else {
            continue;
        };
        let error = origin::bind(port).await.expect_err("the port is held");
        assert_eq!(error.slug(), "port_in_use", "{error}");
        return;
    }
    panic!("no port free on both families in 8 tries");
}

const CHILD: &str = "HEX_GATE_ORIGIN_CHILD";

/// The playwright image the gate probes ran in: Ubuntu 24.04, so the test
/// binary built on a matching host runs in it. It is never pulled by a test.
const IMAGE: &str = "mcr.microsoft.com/playwright@sha256:d25b33f3d4d72b7cdc149823ebe8ced8df5d9cd2ceb543cfc92e1bfac071d2e5";

fn docker_ok(args: &[&str]) -> bool {
    Command::new("docker")
        .args(args)
        .output()
        .is_ok_and(|output| output.status.success())
}

/// With no IPv6 loopback the origin listener stays on IPv4, because nothing
/// can bind `::1` then. The test binary runs itself in a container with IPv6
/// off, as the probe did; with no docker, or without the image, it is
/// skipped.
#[tokio::test]
async fn ipv4_only_fallback_in_a_container_without_ipv6() {
    if std::env::var_os(CHILD).is_some() {
        assert!(
            !has_ipv6_loopback(),
            "the container left ::1 in place, so the fallback is not exercised"
        );
        let port = free_port();
        let listeners = origin::bind(port).await.expect("IPv4 alone binds");
        assert_eq!(
            listeners.addrs(),
            vec![SocketAddr::from((Ipv4Addr::LOCALHOST, port))]
        );
        println!("ipv4-only-ok");
        return;
    }
    if !docker_ok(&["info"]) {
        eprintln!("skipped: no docker, the IPv4-only fallback needs a container with IPv6 off");
        return;
    }
    if !docker_ok(&["image", "inspect", IMAGE]) {
        eprintln!("skipped: the image {IMAGE} is not local, a test never pulls it");
        return;
    }
    let exe = std::env::current_exe().expect("the test binary's path");
    let name = format!("hex-gate-origin-{}", std::process::id());
    let output = Command::new("docker")
        .args(["run", "--rm", "--name", &name, "--network", "none"])
        .args(["--sysctl", "net.ipv6.conf.all.disable_ipv6=1"])
        .args(["--sysctl", "net.ipv6.conf.default.disable_ipv6=1"])
        .args(["--sysctl", "net.ipv6.conf.lo.disable_ipv6=1"])
        .args(["-e", &format!("{CHILD}=1")])
        .arg("-v")
        .arg(format!("{}:/origin-test:ro", exe.display()))
        .arg(IMAGE)
        .args([
            "/origin-test",
            "--exact",
            "ipv4_only_fallback_in_a_container_without_ipv6",
            "--nocapture",
        ])
        .output()
        .expect("docker runs");
    if !output.status.success() {
        // Only this run's own container, by the name it was started with.
        docker_ok(&["rm", "-f", &name]);
    }
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success(), "{text}");
    assert!(text.contains("ipv4-only-ok"), "{text}");
}

// ---------------------------------------------------------------------
// Self-probe
// ---------------------------------------------------------------------

struct Server {
    addrs: Vec<SocketAddr>,
    port: u16,
    stop: Option<oneshot::Sender<()>>,
    task: JoinHandle<std::io::Result<()>>,
}

impl Server {
    async fn start(limits: Limits) -> Self {
        let (listeners, port) = bind_any().await;
        let addrs = listeners.addrs();
        let app = origin::app(&state(port), Arc::new(NoCredentials));
        let (stop, wait) = oneshot::channel::<()>();
        let task = tokio::spawn(origin::serve(listeners, app, limits, async move {
            wait.await.ok();
        }));
        Self {
            addrs,
            port,
            stop: Some(stop),
            task,
        }
    }

    fn host(&self) -> String {
        format!("hex-gate.localhost:{}", self.port)
    }

    fn v4(&self) -> SocketAddr {
        SocketAddr::from((Ipv4Addr::LOCALHOST, self.port))
    }

    async fn stop(mut self) {
        if let Some(stop) = self.stop.take() {
            stop.send(()).ok();
        }
        let joined = ok(timeout(GUARD, self.task).await, "serve ends after shutdown");
        ok(ok(joined, "serve does not panic"), "serve ends cleanly");
    }
}

/// A listener that answers every request with `reply(request text)`.
async fn foreign(
    reply: impl Fn(&str) -> String + Send + 'static,
) -> (SocketAddr, Arc<Mutex<Vec<String>>>) {
    let listener = ok(
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await,
        "foreign bind",
    );
    let addr = ok(listener.local_addr(), "its address");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut buf = vec![0_u8; 4096];
            let read = stream.read(&mut buf).await.unwrap_or(0);
            let request = String::from_utf8_lossy(buf.get(..read).unwrap_or_default()).into_owned();
            let body = reply(&request);
            log.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request);
            let answer = format!(
                "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            // The prober may hang up first; there is nobody to tell.
            stream.write_all(answer.as_bytes()).await.ok();
            stream.shutdown().await.ok();
        }
    });
    (addr, seen)
}

fn nonce_of(request: &str) -> String {
    request
        .lines()
        .next()
        .and_then(|line| line.split("n=").nth(1))
        .and_then(|rest| rest.split(' ').next())
        .unwrap_or_default()
        .to_owned()
}

#[tokio::test]
async fn the_probe_accepts_the_daemons_own_answer() {
    let server = Server::start(Limits::default()).await;
    assert_eq!(
        origin::self_probe(&server.addrs, &server.host()).await,
        ProbeVerdict::Ours
    );
    assert_eq!(ProbeVerdict::Ours.drain_reason(), None);
    server.stop().await;
}

/// A reply without the daemon's own per-start answer, whether canned or an
/// echo of the nonce it was asked with, drains the daemon with
/// `port_squatted`.
#[tokio::test]
async fn the_probe_drains_on_a_foreign_answer() {
    let server = Server::start(Limits::default()).await;
    let (canned, _) = foreign(|_| "hello".to_owned()).await;
    let (echo, _) = foreign(nonce_of).await;
    for squatter in [canned, echo] {
        let verdict = origin::self_probe(&[squatter], &server.host()).await;
        assert_eq!(verdict, ProbeVerdict::Squatted { addr: squatter });
        assert_eq!(verdict.drain_reason(), Some("port_squatted"));
        // One family's squatter is enough, wherever it sits in the list.
        let mixed = [server.v4(), squatter];
        assert_eq!(
            origin::self_probe(&mixed, &server.host()).await,
            ProbeVerdict::Squatted { addr: squatter }
        );
    }
    server.stop().await;
}

/// The probe is `GET /_gate/probe?n=<nonce>` to the gate host, with a fresh
/// nonce each time so an old answer replays nothing.
#[tokio::test]
async fn the_probe_asks_with_a_fresh_nonce() {
    let (squatter, seen) = foreign(|_| "x".to_owned()).await;
    let host = format!("hex-gate.localhost:{PORT}");
    for _ in 0..2 {
        origin::self_probe(&[squatter], &host).await;
    }
    let requests = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(requests.len(), 2);
    for request in &requests {
        assert!(request.starts_with("GET /_gate/probe?n="), "{request}");
        assert!(
            request
                .to_ascii_lowercase()
                .contains(&format!("host: {host}")),
            "{request}"
        );
        assert!(nonce_of(request).len() >= 16, "{request}");
    }
    assert_ne!(nonce_of(&requests[0]), nonce_of(&requests[1]));
}

/// A refused connection is not a squatter's answer: the verdict names the
/// address and drains nothing.
#[tokio::test]
async fn a_refused_probe_connection_is_unreachable() {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, free_port()));
    let verdict = origin::self_probe(&[addr], "hex-gate.localhost:7741").await;
    assert_eq!(verdict, ProbeVerdict::Unreachable { addr });
    assert_eq!(verdict.drain_reason(), None);
}

#[test]
fn the_probe_runs_every_minute() {
    assert_eq!(PROBE_INTERVAL, Duration::from_secs(60));
}

// ---------------------------------------------------------------------
// Limits
// ---------------------------------------------------------------------

#[test]
fn limits_default_to_the_documented_values() {
    let limits = Limits::default();
    assert_eq!(limits.header_read_timeout, Duration::from_secs(10));
    assert_eq!(limits.max_header_bytes, 16 * 1024);
    assert_eq!(limits.max_connections, 64);
    assert_eq!(limits.max_body_bytes, 16 * 1024);
    assert_eq!(limits.ws_client_message_bytes, 16 * 1024);
    assert_eq!(limits.ws_server_message_bytes, 256 * 1024);
    assert_eq!(limits.ws_queue_frames, 1024);
    assert_eq!(limits.ws_queue_bytes, 4 * 1024 * 1024);
    assert_eq!(limits.drain_abort, Duration::from_secs(5));
    assert_eq!(WS_SLOW_CONSUMER, 4008);
}

/// Sends `request`, reads until the server closes and returns what came back;
/// a reset counts as a close.
async fn exchange(addr: SocketAddr, request: &[u8]) -> Vec<u8> {
    let mut stream = ok(TcpStream::connect(addr).await, "connect");
    // A server that refuses early closes while the request is still going out.
    stream.write_all(request).await.ok();
    let mut out = Vec::new();
    let read = ok(
        timeout(GUARD, stream.read_to_end(&mut out)).await,
        "the server answers or closes in time",
    );
    // A reset mid-read is a close like any other; what arrived is the answer.
    read.ok();
    out
}

fn status_of(raw: &[u8]) -> Option<u16> {
    std::str::from_utf8(raw.get(9..12)?).ok()?.parse().ok()
}

fn request_with(host: &str, extra: &str) -> Vec<u8> {
    format!("GET /nowhere HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n{extra}\r\n")
        .into_bytes()
}

/// The listener serves the shell: a request over a real socket gets the
/// headers and a refusal for a foreign `Host`.
#[tokio::test]
async fn the_listener_serves_the_app() {
    let server = Server::start(Limits::default()).await;
    let raw = exchange(server.v4(), &request_with(&server.host(), "")).await;
    let text = String::from_utf8_lossy(&raw).to_ascii_lowercase();
    assert_eq!(status_of(&raw), Some(404), "{text}");
    assert!(text.contains("x-content-type-options: nosniff"), "{text}");
    let raw = exchange(server.v4(), &request_with("evil.example:7741", "")).await;
    assert_eq!(status_of(&raw), Some(403));
    server.stop().await;
}

/// Request headers are read up to 16 KiB; more is refused or the connection
/// closed, and a request just under the cap is served.
#[tokio::test]
async fn request_headers_over_16_kib_are_refused() {
    let server = Server::start(Limits::default()).await;
    let pad = |bytes: usize| format!("X-Pad: {}\r\n", "a".repeat(bytes));
    let raw = exchange(server.v4(), &request_with(&server.host(), &pad(8 * 1024))).await;
    assert_eq!(status_of(&raw), Some(404), "8 KiB of header is served");
    let raw = exchange(server.v4(), &request_with(&server.host(), &pad(20 * 1024))).await;
    assert!(
        matches!(status_of(&raw), None | Some(400 | 431)),
        "{:?}",
        String::from_utf8_lossy(&raw[..raw.len().min(80)])
    );
    server.stop().await;
}

/// A connection that stops in the middle of its headers is cut off at the
/// header-read timeout. The test shortens the timeout and only waits for the
/// close.
#[tokio::test]
async fn a_stalled_header_read_is_cut_off() {
    let limits = Limits {
        header_read_timeout: Duration::from_millis(200),
        ..Limits::default()
    };
    let server = Server::start(limits).await;
    let raw = exchange(server.v4(), b"GET /nowhere HTTP/1.1\r\nHost: hex-gate").await;
    assert!(matches!(status_of(&raw), None | Some(408)), "{raw:?}");
    let raw = exchange(server.v4(), &request_with(&server.host(), "")).await;
    assert_eq!(
        status_of(&raw),
        Some(404),
        "a whole request still gets through"
    );
    server.stop().await;
}

/// Past the connection cap a new connection waits for a free slot: it is not
/// answered while the cap is full and is served once one closes.
#[tokio::test]
async fn connections_over_the_cap_wait_for_a_free_slot() {
    let limits = Limits {
        max_connections: 2,
        header_read_timeout: Duration::from_secs(30),
        ..Limits::default()
    };
    let server = Server::start(limits).await;
    let first = TcpStream::connect(server.v4()).await.expect("first");
    let _second = TcpStream::connect(server.v4()).await.expect("second");
    let mut third = TcpStream::connect(server.v4()).await.expect("third");
    third
        .write_all(&request_with(&server.host(), ""))
        .await
        .expect("third writes");
    let mut answer = Vec::new();
    let waited = timeout(SILENCE, third.read_buf(&mut answer)).await;
    assert!(
        waited.is_err(),
        "answered while the cap was full: {answer:?}"
    );
    drop(first);
    timeout(GUARD, third.read_to_end(&mut answer))
        .await
        .expect("served once a slot is free")
        .ok();
    assert_eq!(status_of(&answer), Some(404), "{answer:?}");
    server.stop().await;
}

#[tokio::test]
async fn shutdown_ends_serve() {
    let server = Server::start(Limits::default()).await;
    server.stop().await;
}
