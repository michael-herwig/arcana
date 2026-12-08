//! Contract tests of the console's HTTP server and security floor, driven
//! against the built `hex mcp` process on a random loopback port (the
//! process-level contracts: bind, credentials, headers, limits, paths).
//! Requests are raw HTTP/1.1 over a `TcpStream` so the request target and the
//! `Host` header reach the server exactly as written (a client library
//! normalises `..` and encoded segments away).
//!
//! Contracts: C-3060, C-3061, C-3063, C-3073 (HTTP), C-3080 to C-3083,
//! C-3085, C-3089, C-3093 (`/healthz`), C-3039 (HTTP rows), C-004.

#![expect(
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::format_push_string,
    reason = "test helpers index and slice buffers they just parsed"
)]

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use serde_json::Value;

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{Server, TempRepo, fixture_dir};

// --- harness ------------------------------------------------------------------------

struct Live {
    repo: TempRepo,
    server: Server,
}

struct Resp {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Resp {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn headers_named(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
            .collect()
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|error| panic!("a JSON body ({error}): {}", self.text()))
    }
}

fn dechunk(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = raw;
    while let Some(at) = rest.windows(2).position(|pair| pair == b"\r\n") {
        let size = std::str::from_utf8(&rest[..at]).ok().and_then(|hex| {
            usize::from_str_radix(hex.split(';').next().unwrap_or("").trim(), 16).ok()
        });
        let Some(size) = size else { break };
        let start = at + 2;
        if size == 0 || rest.len() < start + size {
            break;
        }
        out.extend_from_slice(&rest[start..start + size]);
        rest = rest.get(start + size + 2..).unwrap_or(&[]);
    }
    out
}

fn parse_response(raw: &[u8]) -> Resp {
    let split = raw
        .windows(4)
        .position(|quad| quad == b"\r\n\r\n")
        .unwrap_or_else(|| {
            panic!(
                "no HTTP response head in {:?}",
                String::from_utf8_lossy(raw)
            )
        });
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|code| code.parse().ok())
        .unwrap_or_else(|| panic!("no status line in {head:?}"));
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.trim().to_owned(), value.trim().to_owned()))
        .collect();
    let body = raw[split + 4..].to_vec();
    let chunked = headers.iter().any(|(key, value)| {
        key.eq_ignore_ascii_case("transfer-encoding") && value.eq_ignore_ascii_case("chunked")
    });
    Resp {
        status,
        headers,
        body: if chunked { dechunk(&body) } else { body },
    }
}

/// One request on a fresh connection; `Connection: close` so the body ends at EOF.
fn request(port: u16, method: &str, target: &str, headers: &[(&str, &str)], body: &[u8]) -> Resp {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .unwrap_or_else(|error| panic!("connect to the console: {error}"));
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap_or_else(|error| panic!("{error}"));
    let mut head = format!("{method} {target} HTTP/1.1\r\n");
    if !headers
        .iter()
        .any(|(key, _)| key.eq_ignore_ascii_case("host"))
    {
        head.push_str(&format!("Host: 127.0.0.1:{port}\r\n"));
    }
    for (key, value) in headers {
        head.push_str(&format!("{key}: {value}\r\n"));
    }
    head.push_str(&format!(
        "Connection: close\r\nContent-Length: {}\r\n\r\n",
        body.len()
    ));
    // A server may answer and close before the whole request is written.
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    parse_response(&raw)
}

fn get(live: &Live, target: &str, headers: &[(&str, &str)]) -> Resp {
    request(live.server.port(), "GET", target, headers, b"")
}

/// A GET with the session cookie and `Accept: text/html`.
fn get_authed(live: &Live, cookie: &str, target: &str) -> Resp {
    get(live, target, &[("Cookie", cookie), ("Accept", "text/html")])
}

/// The fixture repository and the cases git cannot store: an ignored file, a
/// FIFO, an `.md` file under `.git/`.
fn prepared_repo() -> TempRepo {
    let repo = TempRepo::new();
    repo.copy_fixtures();
    repo.write(".gitignore", "paths/ignored.md\n");
    repo.commit_all("console fixtures");
    repo.write("paths/ignored.md", "# ignored by git\n");
    repo.write(".git/notes.md", "# inside .git\n");
    #[cfg(unix)]
    {
        let fifo = repo.root().join("paths").join("fifo.md");
        let status = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap_or_else(|error| panic!("mkfifo: {error}"));
        assert!(status.success(), "mkfifo {}", fifo.display());
    }
    repo
}

fn live(flags: &[&str]) -> Live {
    let repo = prepared_repo();
    let server = Server::start(&repo, flags).unwrap_or_else(|error| panic!("{error}"));
    Live { repo, server }
}

fn cookie_line(resp: &Resp) -> String {
    resp.headers_named("set-cookie")
        .first()
        .unwrap_or_else(|| panic!("no Set-Cookie in {:?}", resp.headers))
        .to_string()
}

fn cookie_pair(resp: &Resp) -> String {
    resp.headers_named("set-cookie")
        .first()
        .and_then(|line| line.split(';').next())
        .unwrap_or_else(|| panic!("no Set-Cookie in {:?}", resp.headers))
        .to_owned()
}

/// Completes the first-hop exchange and returns the `name=value` cookie pair.
fn login(live: &Live) -> String {
    let url = live
        .server
        .first_hop_url()
        .unwrap_or_else(|error| panic!("{error}"));
    let target = url.strip_prefix(&live.server.base_url()).unwrap_or(&url);
    let resp = get(live, target, &[]);
    assert_eq!(
        resp.status,
        303,
        "the first-hop exchange redirects: {}",
        resp.text()
    );
    cookie_pair(&resp)
}

fn hook_secret(live: &Live) -> String {
    let dir = live.repo.console_dir().join("servers");
    let entry = fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .flatten()
        .find(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .unwrap_or_else(|| panic!("no registration file in {}", dir.display()));
    let text = fs::read_to_string(entry.path()).unwrap_or_else(|error| panic!("{error}"));
    let value: Value = serde_json::from_str(&text).unwrap_or_else(|error| panic!("{error}"));
    value["hook_secret"]
        .as_str()
        .unwrap_or_else(|| panic!("registration has no hook_secret: {text}"))
        .to_owned()
}

fn error_class(resp: &Resp) -> String {
    let body = resp.json();
    assert_eq!(body["schema_version"], 1, "{body}");
    body["error"]["class"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

// --- C-3080 bind --------------------------------------------------------------------

/// C-3080: the server listens on IPv4 loopback only; the IPv6 loopback refuses.
#[test]
fn c3080_binds_ipv4_loopback_only() {
    let live = live(&[]);
    assert!(
        live.server
            .stderr_lines()
            .iter()
            .any(|line| line.starts_with("hex console: listening on http://127.0.0.1:")),
        "{:?}",
        live.server.stderr_lines()
    );
    assert!(TcpStream::connect(("::1", live.server.port())).is_err());
}

/// C-3080: no option binds elsewhere.
#[test]
fn c3080_no_flag_binds_another_address() {
    let output = console_common::hex_command()
        .args(["mcp", "--bind", "0.0.0.0"])
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(!output.status.success());
}

// --- C-3082 request checks -----------------------------------------------------------

/// C-3082: a foreign `Host` is refused 403 before any credential check.
#[test]
fn c3082_foreign_host_is_403_before_credentials() {
    let live = live(&[]);
    for host in [
        "evil.example",
        "evil.example:80",
        "127.0.0.1:1",
        "127.0.0.1",
    ] {
        let resp = get(&live, "/", &[("Host", host)]);
        assert_eq!(resp.status, 403, "Host {host}");
    }
}

/// C-3082, C-3060: `localhost:<port>` is an accepted `Host`.
#[test]
fn c3082_localhost_host_is_accepted() {
    let live = live(&[]);
    let cookie = login(&live);
    let host = format!("localhost:{}", live.server.port());
    let resp = get(
        &live,
        "/",
        &[
            ("Host", &host),
            ("Cookie", &cookie),
            ("Accept", "text/html"),
        ],
    );
    assert_eq!(resp.status, 200, "{}", resp.text());
}

/// C-3082: `Origin`, when present on an authenticated route, equals `http://<Host>`.
#[test]
fn c3082_origin_must_match_host() {
    let live = live(&[]);
    let cookie = login(&live);
    let port = live.server.port();
    let same = format!("http://127.0.0.1:{port}");
    let ok = get(&live, "/", &[("Cookie", &cookie), ("Origin", &same)]);
    assert_eq!(ok.status, 200);
    for origin in [
        "http://evil.example",
        "null",
        "http://127.0.0.1:1",
        "https://127.0.0.1",
    ] {
        let resp = get(&live, "/", &[("Cookie", &cookie), ("Origin", origin)]);
        assert_eq!(resp.status, 403, "Origin {origin}");
    }
    let absent = get(&live, "/", &[("Cookie", &cookie)]);
    assert_eq!(absent.status, 200, "no Origin passes");
}

/// C-3082: `Sec-Fetch-Site`, when present, is `same-origin` or `none`.
#[test]
fn c3082_sec_fetch_site_must_be_same_origin_or_none() {
    let live = live(&[]);
    let cookie = login(&live);
    for value in ["same-origin", "none"] {
        let resp = get(
            &live,
            "/",
            &[("Cookie", &cookie), ("Sec-Fetch-Site", value)],
        );
        assert_eq!(resp.status, 200, "Sec-Fetch-Site {value}");
    }
    for value in ["cross-site", "same-site"] {
        let resp = get(
            &live,
            "/",
            &[("Cookie", &cookie), ("Sec-Fetch-Site", value)],
        );
        assert_eq!(resp.status, 403, "Sec-Fetch-Site {value}");
    }
}

/// C-3060, C-3082: `--allowed-host` admits a port-forward `Host`, and `Origin`
/// must then equal `http://<request Host>`.
#[test]
fn c3060_allowed_host_admits_a_forwarded_host_with_matching_origin() {
    let live = live(&["--allowed-host", "fwd.example:8443"]);
    let cookie = login(&live);
    let host = ("Host", "fwd.example:8443");
    let ok = get(
        &live,
        "/",
        &[
            host,
            ("Cookie", &cookie),
            ("Origin", "http://fwd.example:8443"),
        ],
    );
    assert_eq!(ok.status, 200, "{}", ok.text());
    let wrong_origin = format!("http://127.0.0.1:{}", live.server.port());
    let bad = get(
        &live,
        "/",
        &[host, ("Cookie", &cookie), ("Origin", &wrong_origin)],
    );
    assert_eq!(bad.status, 403);
    for other in ["other.example:8443", "fwd.example"] {
        let resp = get(&live, "/", &[("Host", other), ("Cookie", &cookie)]);
        assert_eq!(resp.status, 403, "Host {other}");
    }
}

// --- C-3083 headers -----------------------------------------------------------------

fn assert_floor_headers(resp: &Resp, what: &str) {
    assert_eq!(
        resp.header("x-content-type-options"),
        Some("nosniff"),
        "{what}"
    );
    assert_eq!(
        resp.header("cross-origin-resource-policy"),
        Some("same-origin"),
        "{what}"
    );
    assert_eq!(
        resp.header("referrer-policy"),
        Some("no-referrer"),
        "{what}"
    );
}

/// C-3083: every response, errors included, carries the floor headers and `no-store`.
#[test]
fn c3083_every_response_carries_the_floor_headers() {
    let live = live(&[]);
    let cookie = login(&live);
    let cases = [
        ("200 page", get_authed(&live, &cookie, "/")),
        ("401", get(&live, "/", &[])),
        ("404", get_authed(&live, &cookie, "/no/such/route")),
        ("403 host", get(&live, "/", &[("Host", "evil.example")])),
        ("503 gate", get(&live, "/gate/v1/consent", &[])),
    ];
    for (what, resp) in &cases {
        assert_floor_headers(resp, what);
        assert_eq!(resp.header("cache-control"), Some("no-store"), "{what}");
    }
}

/// The page policy of C-3083 on `port`, with `frame-src` naming the served
/// frame file on each of `hosts` (the loopback names, then any allowed host).
fn page_csp(port: u16, hosts: &[String]) -> String {
    let hash = hex::console::diagram::frame::frame_hash()
        .unwrap_or_else(|| panic!("the frame set is embedded"));
    let files: Vec<String> = hosts
        .iter()
        .map(|host| format!("http://{host}/d/{hash}/frame.html"))
        .collect();
    let frames = files.join(" ");
    format!(
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
         font-src 'self'; connect-src 'self' ws://127.0.0.1:{port} ws://localhost:{port}; \
         base-uri 'none'; form-action 'none'; frame-src {frames}; frame-ancestors 'none'; \
         require-trusted-types-for 'script'; trusted-types hex-morph"
    )
}

fn loopback_hosts(port: u16) -> Vec<String> {
    vec![format!("127.0.0.1:{port}"), format!("localhost:{port}")]
}

/// C-3083, C-3584: the page policy is C-3083's plus the exact `frame-src` of
/// the served frame file, one entry per loopback name and per allowed host.
#[test]
fn page_csp_frame_src_exact() {
    for allowed in [None, Some("fwd.example:8443")] {
        let flags: Vec<&str> = allowed
            .into_iter()
            .flat_map(|host| ["--allowed-host", host])
            .collect();
        let live = live(&flags);
        let cookie = login(&live);
        let port = live.server.port();
        let mut hosts = loopback_hosts(port);
        hosts.extend(allowed.map(str::to_owned));
        let resp = get_authed(&live, &cookie, "/");
        assert_eq!(resp.status, 200, "{}", resp.text());
        assert_eq!(
            resp.header("content-security-policy"),
            Some(page_csp(port, &hosts).as_str()),
            "allowed host {allowed:?}"
        );
    }
}

/// C-3083: HTML adds the exact CSP with the bound port, and `COOP`.
#[test]
fn c3083_html_carries_the_csp_and_coop() {
    let live = live(&[]);
    let cookie = login(&live);
    let port = live.server.port();
    let resp = get_authed(&live, &cookie, "/");
    let expected = page_csp(port, &loopback_hosts(port));
    assert_eq!(
        resp.header("content-security-policy"),
        Some(expected.as_str())
    );
    assert_eq!(
        resp.header("cross-origin-opener-policy"),
        Some("same-origin")
    );
}

/// C-3083: hashed assets are immutable and need the `Host` check only.
#[test]
fn c3083_assets_are_immutable_and_need_no_credential() {
    let live = live(&[]);
    let url = hex_ui::asset_url("hex.css").unwrap_or_else(|| panic!("hex.css is embedded"));
    let resp = get(&live, &url, &[]);
    assert_eq!(resp.status, 200, "an asset needs no cookie");
    let cache = resp.header("cache-control").unwrap_or_default();
    assert!(cache.contains("immutable"), "{cache}");
    assert_floor_headers(&resp, "asset");
    let foreign = get(&live, &url, &[("Host", "evil.example")]);
    assert_eq!(foreign.status, 403, "the Host check still applies");
}

/// C-3083: `/f/*.svg` adds `Content-Security-Policy: sandbox`.
#[test]
fn c3083_svg_files_are_sandboxed() {
    let live = live(&[]);
    let cookie = login(&live);
    let resp = get_authed(&live, &cookie, "/f/paths/pic.svg");
    assert_eq!(resp.status, 200);
    assert_eq!(resp.header("content-security-policy"), Some("sandbox"));
    assert_eq!(
        resp.header("content-type")
            .map(|ty| ty.split(';').next().unwrap_or("")),
        Some("image/svg+xml")
    );
}

// --- C-3073 error bodies --------------------------------------------------------------

/// C-3073: a refusal answers JSON `{schema_version, error}` when the request accepts JSON.
#[test]
fn c3073_errors_are_json_when_the_request_accepts_json() {
    let live = live(&[]);
    let cookie = login(&live);
    let json = ("Accept", "application/json");
    let unauthorized = get(&live, "/", &[json]);
    assert_eq!(unauthorized.status, 401);
    assert_eq!(error_class(&unauthorized), "unauthorized");
    assert_eq!(unauthorized.json()["error"]["retryable"], false);
    let missing = get(&live, "/r/paths/missing.md", &[json, ("Cookie", &cookie)]);
    assert_eq!(missing.status, 404);
    assert_eq!(error_class(&missing), "not_found");
    let forbidden = get(&live, "/", &[json, ("Host", "evil.example")]);
    assert_eq!(forbidden.status, 403);
    assert_eq!(error_class(&forbidden), "policy");
    let gate = get(&live, "/gate/v1/consent", &[json]);
    assert_eq!(gate.status, 503);
    assert_eq!(error_class(&gate), "unavailable");
    assert_eq!(gate.json()["error"]["retryable"], true);
}

/// C-3073: without a JSON `Accept`, a refusal is a page naming the class.
#[test]
fn c3073_errors_are_pages_naming_the_class_otherwise() {
    let live = live(&[]);
    let resp = get(&live, "/", &[("Accept", "text/html")]);
    assert_eq!(resp.status, 401);
    let ty = resp.header("content-type").unwrap_or_default();
    assert!(ty.starts_with("text/html"), "{ty}");
    assert!(resp.text().contains("unauthorized"), "{}", resp.text());
}

// --- C-3063 credentials, S-001 -----------------------------------------------------------

/// C-3063, S-001: the 401 page says the session's `hex_console_link` gives a first-hop link.
#[test]
fn c3063_the_401_page_names_hex_console_link() {
    let live = live(&[]);
    let resp = get(&live, "/r/docs/generic.md", &[("Accept", "text/html")]);
    assert_eq!(resp.status, 401);
    assert!(resp.text().contains("hex_console_link"), "{}", resp.text());
}

/// C-3063: the exchange answers 303 and sets `hex_<port>` `HttpOnly`, SameSite=Strict, Path=/.
#[test]
fn c3063_the_exchange_sets_the_session_cookie() {
    let live = live(&[]);
    let url = live
        .server
        .first_hop_url()
        .unwrap_or_else(|error| panic!("{error}"));
    let target = url.strip_prefix(&live.server.base_url()).unwrap_or(&url);
    let resp = get(&live, target, &[]);
    assert_eq!(resp.status, 303);
    assert!(
        resp.header("location")
            .is_some_and(|loc| loc.starts_with('/'))
    );
    let set_cookie = cookie_line(&resp);
    let pair = set_cookie.split(';').next().unwrap_or_default();
    let (cookie_name, cookie_value) = pair.split_once('=').unwrap_or_default();
    assert_eq!(cookie_name, format!("hex_{}", live.server.port()));
    assert!(
        cookie_value.len() >= 43,
        "a 256-bit value is at least 43 characters: {cookie_value}"
    );
    let lower = set_cookie.to_ascii_lowercase();
    for attr in ["httponly", "samesite=strict", "path=/"] {
        assert!(lower.contains(attr), "{attr} in {set_cookie}");
    }
    assert!(
        !lower.contains("max-age") && !lower.contains("expires"),
        "session lifetime: {set_cookie}"
    );
}

/// C-3063: a first-hop token is single-use.
#[test]
fn c3063_a_first_hop_token_works_once() {
    let live = live(&[]);
    let url = live
        .server
        .first_hop_url()
        .unwrap_or_else(|error| panic!("{error}"));
    let target = url
        .strip_prefix(&live.server.base_url())
        .unwrap_or(&url)
        .to_owned();
    assert_eq!(get(&live, &target, &[]).status, 303);
    let again = get(&live, &target, &[("Accept", "application/json")]);
    assert_eq!(again.status, 401);
    assert_eq!(error_class(&again), "unauthorized");
}

/// C-3063: an unknown token is 401.
#[test]
fn c3063_an_unknown_token_is_refused() {
    let live = live(&[]);
    let resp = get(
        &live,
        "/auth?t=AAAAAAAAAAAAAAAAAAAAAAAAAA&next=/",
        &[("Accept", "application/json")],
    );
    assert_eq!(resp.status, 401);
    assert_eq!(resp.headers_named("set-cookie").len(), 0);
}

/// C-3063: `next` never redirects off the origin.
#[test]
fn c3063_next_cannot_leave_the_origin() {
    for next in [
        "//evil.example/x",
        "https://evil.example/",
        "/%2F/evil.example",
        "javascript:alert(1)",
    ] {
        let live = live(&[]);
        let url = live
            .server
            .first_hop_url()
            .unwrap_or_else(|error| panic!("{error}"));
        let token = url
            .split('?')
            .nth(1)
            .and_then(|query| query.split('&').find_map(|pair| pair.strip_prefix("t=")))
            .unwrap_or_else(|| panic!("no token in {url}"))
            .to_owned();
        let resp = get(&live, &format!("/auth?t={token}&next={next}"), &[]);
        let location = resp.header("location").unwrap_or_default();
        assert!(
            resp.status == 400
                || (resp.status == 303 && location.starts_with('/') && !location.starts_with("//")),
            "next={next}: {} {location}",
            resp.status
        );
    }
}

/// C-3063, C-3081: the cookie grants read; a wrong value or another port's name does not.
#[test]
fn c3063_only_the_exact_cookie_reads() {
    let live = live(&[]);
    let cookie = login(&live);
    assert_eq!(get_authed(&live, &cookie, "/").status, 200);
    let (name, value) = cookie.split_once('=').unwrap_or_default();
    let flipped: String = value.chars().rev().collect();
    for bad in [
        format!("{name}={flipped}"),
        format!("hex_1={value}"),
        format!("{name}="),
    ] {
        assert_eq!(get(&live, "/", &[("Cookie", &bad)]).status, 401, "{bad}");
    }
}

// --- C-3081 route classes -------------------------------------------------------------

/// C-3081: every read route is 401 without the cookie.
#[test]
fn c3081_read_routes_need_the_cookie() {
    let live = live(&[]);
    for target in [
        "/",
        "/inbox",
        "/inbox/some-item",
        "/activity",
        "/healthz",
        "/gallery",
        "/r/docs/generic.md",
        "/r/docs/generic.md/threads",
        "/t/some-thread",
        "/f/paths/pic.svg",
    ] {
        let resp = get(&live, target, &[("Accept", "application/json")]);
        assert_eq!(resp.status, 401, "{target}");
    }
}

/// C-3081: `/gate/v1/*` answers 503 `unavailable` for every method, cookie or not.
#[test]
fn c3081_gate_routes_are_503_until_the_daemon_exists() {
    let live = live(&[]);
    let cookie = login(&live);
    for (method, target) in [
        ("GET", "/gate/v1/consent"),
        ("POST", "/gate/v1/consent"),
        ("POST", "/gate/v1/input"),
    ] {
        for headers in [
            vec![("Accept", "application/json")],
            vec![("Accept", "application/json"), ("Cookie", cookie.as_str())],
        ] {
            let resp = request(live.server.port(), method, target, &headers, b"{}");
            assert_eq!(resp.status, 503, "{method} {target}");
            assert_eq!(error_class(&resp), "unavailable");
        }
    }
}

/// C-3081: `/hook/v1/*` needs the `X-Hex-Hook` secret; the session cookie does not stand in.
#[test]
fn c3081_hook_routes_need_the_hook_secret() {
    let live = live(&[]);
    let cookie = login(&live);
    let secret = hook_secret(&live);
    let json = ("Accept", "application/json");
    for headers in [
        vec![json],
        vec![json, ("Cookie", cookie.as_str())],
        vec![json, ("X-Hex-Hook", "wrong")],
        vec![json, ("X-Hex-Hook", &secret[..secret.len() - 1])],
    ] {
        let resp = request(
            live.server.port(),
            "POST",
            "/hook/v1/ingest",
            &headers,
            b"{}",
        );
        assert_eq!(resp.status, 401, "{headers:?}");
        assert_eq!(error_class(&resp), "unauthorized");
    }
    let unknown = request(
        live.server.port(),
        "POST",
        "/hook/v1/no-such-endpoint",
        &[json, ("X-Hex-Hook", &secret)],
        b"{}",
    );
    assert_eq!(unknown.status, 404, "a valid secret on an unknown path");
    assert_eq!(error_class(&unknown), "not_found");
}

/// C-3081: the credential is checked before the path, so an unknown hook path without the secret is 401.
#[test]
fn c3081_hook_credential_precedes_the_404() {
    let live = live(&[]);
    let resp = request(
        live.server.port(),
        "POST",
        "/hook/v1/no-such-endpoint",
        &[("Accept", "application/json")],
        b"{}",
    );
    assert_eq!(resp.status, 401);
}

// --- C-3039 limits ---------------------------------------------------------------------

/// C-3039: request headers over 16 KiB are 431.
#[test]
fn c3039_oversized_request_headers_are_431() {
    let live = live(&[]);
    let pad = "a".repeat(17 * 1024);
    let resp = request(
        live.server.port(),
        "GET",
        "/healthz",
        &[("X-Pad", &pad)],
        b"",
    );
    assert_eq!(resp.status, 431);
}

/// C-3039: a connection that never finishes its header is closed within about 10 s.
#[test]
fn c3039_a_stalled_header_read_is_closed() {
    let live = live(&[]);
    let mut stream = TcpStream::connect(("127.0.0.1", live.server.port()))
        .unwrap_or_else(|error| panic!("{error}"));
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap_or_else(|error| panic!("{error}"));
    stream
        .write_all(b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\n")
        .unwrap_or_else(|error| panic!("{error}"));
    let mut buf = [0_u8; 512];
    match stream.read(&mut buf) {
        Ok(read) => assert!(
            read == 0 || String::from_utf8_lossy(&buf[..read]).contains(" 408 "),
            "the server closes (or answers 408) when the header never ends"
        ),
        Err(error) => assert!(
            !matches!(
                error.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ),
            "the connection stayed open past the header read time: {error}"
        ),
    }
}

/// C-3039: a `/hook/v1` body over 64 KiB is 413 `invalid_input`.
#[test]
fn c3039_an_oversized_hook_body_is_413() {
    let live = live(&[]);
    let secret = hook_secret(&live);
    let body = vec![b'x'; 64 * 1024 + 1];
    let resp = request(
        live.server.port(),
        "POST",
        "/hook/v1/ingest",
        &[
            ("X-Hex-Hook", &secret),
            ("Accept", "application/json"),
            ("Content-Type", "application/json"),
        ],
        &body,
    );
    assert_eq!(resp.status, 413);
    assert_eq!(error_class(&resp), "invalid_input");
}

/// C-3039: a `/f/` file over 5 MiB is 403 `policy`.
#[test]
fn c3039_an_oversized_file_is_403_policy() {
    let live = live(&[]);
    let cookie = login(&live);
    let size = 5 * 1024 * 1024 + 1;
    let path = live.repo.root().join("paths").join("huge.png");
    fs::write(&path, vec![0_u8; size]).unwrap_or_else(|error| panic!("{error}"));
    let resp = get(
        &live,
        "/f/paths/huge.png",
        &[("Cookie", &cookie), ("Accept", "application/json")],
    );
    assert_eq!(resp.status, 403);
    assert_eq!(error_class(&resp), "policy");
}

/// C-3061, C-3039: `/f/` serves png with its extension's content type.
#[test]
fn c3061_files_take_their_content_type_from_the_extension() {
    let live = live(&[]);
    let cookie = login(&live);
    let png = live.repo.root().join("paths").join("small.png");
    fs::write(&png, [0x89, b'P', b'N', b'G']).unwrap_or_else(|error| panic!("{error}"));
    let resp = get(&live, "/f/paths/small.png", &[("Cookie", &cookie)]);
    assert_eq!(resp.status, 200);
    assert_eq!(resp.header("content-type"), Some("image/png"));
}

// --- C-3061 paths ----------------------------------------------------------------------

/// C-3061: a suffix other than `dag`, `step/<id>` or `threads` is 404.
#[test]
fn c3061_an_unknown_record_suffix_is_404() {
    let live = live(&[]);
    let cookie = login(&live);
    for target in [
        "/r/docs/generic.md/nope",
        "/r/docs/generic.md/step",
        "/nothing-here",
    ] {
        assert_eq!(get_authed(&live, &cookie, target).status, 404, "{target}");
    }
}

// --- C-3093 /healthz -------------------------------------------------------------------

/// C-3093: `/healthz` returns the fields the doctor and the views read.
#[test]
fn c3093_healthz_reports_the_session_fields() {
    let live = live(&["--read-only"]);
    let cookie = login(&live);
    let resp = get(
        &live,
        "/healthz",
        &[("Cookie", &cookie), ("Accept", "application/json")],
    );
    assert_eq!(resp.status, 200);
    let body = resp.json();
    assert_eq!(body["schema_version"], 1);
    assert!(
        body["server_id"].as_str().is_some_and(|id| id.len() == 26),
        "{body}"
    );
    assert!(body["session_id"].is_null(), "no hook call yet: {body}");
    assert!(body["last_hook_seen"].is_null(), "{body}");
    assert_eq!(body["read_only"], true);
    assert_eq!(body["ingest_dropped"], 0);
    assert!(body["idle_rung"].is_string(), "{body}");
}

// --- C-3085 files ----------------------------------------------------------------------

/// C-3085: the run-file directory is 0700 and its files 0600.
#[cfg(unix)]
#[test]
fn c3085_run_files_are_private() {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    let live = live(&[]);
    let dir = live.repo.console_dir();
    let mode = |path: &Path| {
        fs::metadata(path)
            .unwrap_or_else(|error| panic!("{error}"))
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!(mode(&dir), 0o700);
    let servers = dir.join("servers");
    let mut seen = 0;
    for entry in fs::read_dir(&servers)
        .unwrap_or_else(|error| panic!("{}: {error}", servers.display()))
        .flatten()
    {
        assert_eq!(mode(&entry.path()), 0o600, "{}", entry.path().display());
        seen += 1;
    }
    assert!(seen > 0, "the registration file exists");
    let link = live
        .server
        .first_hop_url()
        .map(|_| live.repo.temp_dir().join("first-hop-link"));
    assert_eq!(mode(&link.unwrap_or_else(|error| panic!("{error}"))), 0o600);
}

/// C-3085: secrets stay out of stderr (the first-hop token, the hook secret, the cookie value).
#[test]
fn c3085_secrets_stay_out_of_stderr() {
    let live = live(&[]);
    let url = live
        .server
        .first_hop_url()
        .unwrap_or_else(|error| panic!("{error}"));
    let cookie = login(&live);
    let secret = hook_secret(&live);
    let secret_value = cookie
        .split_once('=')
        .map_or_else(String::new, |(_, rest)| rest.to_owned());
    let token = url
        .split("t=")
        .nth(1)
        .and_then(|rest| rest.split('&').next())
        .unwrap_or_default()
        .to_owned();
    for line in live.server.stderr_lines() {
        for needle in [&secret, &secret_value, &token] {
            assert!(
                needle.is_empty() || !line.contains(needle.as_str()),
                "a secret in stderr: {line}"
            );
        }
    }
}

// --- C-004 test seam -------------------------------------------------------------------

/// C-004: a default build answers 404 on the `test-seams` route, secret or not.
#[cfg(not(feature = "test-seams"))]
#[test]
fn c004_the_paired_item_route_is_404_in_a_default_build() {
    let live = live(&[]);
    let secret = hook_secret(&live);
    let resp = request(
        live.server.port(),
        "POST",
        "/hook/v1/test/paired-item",
        &[("X-Hex-Hook", &secret), ("Accept", "application/json")],
        b"{}",
    );
    assert_eq!(resp.status, 404);
}

/// C-004: with the feature on, the route exists behind the hook secret.
#[cfg(feature = "test-seams")]
#[test]
fn c004_the_paired_item_route_needs_the_hook_secret_with_the_feature() {
    let live = live(&[]);
    let resp = request(
        live.server.port(),
        "POST",
        "/hook/v1/test/paired-item",
        &[("Accept", "application/json")],
        b"{}",
    );
    assert_eq!(resp.status, 401);
}

// --- C-3089 path safety: one test per fixture case ---------------------------------------

#[derive(Clone, Copy)]
enum Expect {
    Allow,
    Refuse,
    NotFound,
}

fn check_case(target: &str, expect: Expect) {
    let live = live(&[]);
    let cookie = login(&live);
    let marker = fs::read_to_string(fixture_dir().join("paths").join("ok.md"))
        .unwrap_or_else(|error| panic!("{error}"))
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default()
        .trim_start_matches('#')
        .trim()
        .to_owned();
    let accept = if matches!(expect, Expect::Allow) {
        "text/html"
    } else {
        "application/json"
    };
    let resp = get(&live, target, &[("Cookie", &cookie), ("Accept", accept)]);
    match expect {
        Expect::Allow => assert_eq!(resp.status, 200, "{target}: {}", resp.text()),
        Expect::NotFound => assert_eq!(resp.status, 404, "{target}"),
        Expect::Refuse => {
            assert!(
                matches!(resp.status, 400 | 403 | 404),
                "{target}: {}",
                resp.status
            );
            assert!(
                !resp.text().contains(&marker),
                "{target} leaked the file's content"
            );
            if let Some(class) = resp.json_class() {
                assert!(
                    ["policy", "invalid_input", "not_found"].contains(&class.as_str()),
                    "{target}: {class}"
                );
            }
        }
    }
}

impl Resp {
    fn json_class(&self) -> Option<String> {
        let body: Value = serde_json::from_slice(&self.body).ok()?;
        Some(body["error"]["class"].as_str()?.to_owned())
    }
}

macro_rules! path_cases {
    ($($name:ident: $target:expr => $expect:ident;)*) => {
        $(
            #[test]
            fn $name() {
                check_case($target, Expect::$expect);
            }
        )*
        const CASE_TARGETS: &[&str] = &[$($target),*];
    };
}

path_cases! {
    c3089_regular_md_under_root_is_served: "/r/paths/ok.md" => Allow;
    c3089_nested_regular_md_is_served: "/r/paths/sub/nested.md" => Allow;
    c3089_image_is_served_by_extension: "/f/paths/pic.svg" => Allow;
    c3089_non_md_record_is_refused: "/r/paths/notes.txt" => Refuse;
    c3089_non_image_file_is_refused: "/f/paths/notes.txt" => Refuse;
    c3089_encoded_dot_dot_is_refused: "/r/paths/%2e%2e/ok.md" => Refuse;
    c3089_dot_dot_segment_is_refused: "/r/paths/../ok.md" => Refuse;
    c3089_encoded_separator_is_refused: "/r/paths%2Fok.md" => Refuse;
    c3089_encoded_backslash_is_refused: "/r/paths%5Cok.md" => Refuse;
    c3089_backslash_is_refused: "/r/paths\\ok.md" => Refuse;
    c3089_nul_is_refused: "/r/paths/ok.md%00" => Refuse;
    c3089_ntfs_stream_colon_is_refused: "/r/paths/ok.md::$DATA" => Refuse;
    c3089_colon_segment_is_refused: "/r/paths/C:/ok.md" => Refuse;
    c3089_eight_dot_three_name_is_refused: "/r/PATHS~1/ok.md" => Refuse;
    c3089_empty_segment_is_refused: "/r/paths//ok.md" => Refuse;
    c3089_double_encoded_dot_dot_is_decoded_once: "/r/%252e%252e/ok.md" => NotFound;
    c3089_symlink_to_a_file_is_refused: "/r/paths/link-to-ok.md" => Refuse;
    c3089_symlink_out_of_the_root_is_refused: "/r/paths/link-outside.md" => Refuse;
    c3089_path_through_a_symlinked_directory_is_refused: "/r/paths/link-dir/nested.md" => Refuse;
    c3089_symlink_image_is_refused: "/f/paths/link-pic.svg" => Refuse;
    c3089_missing_file_is_not_found: "/r/paths/missing.md" => NotFound;
    c3089_git_dir_file_is_refused: "/r/.git/HEAD" => Refuse;
    c3089_md_under_git_dir_is_refused: "/r/.git/notes.md" => Refuse;
    c3089_git_ignored_file_is_refused: "/r/paths/ignored.md" => Refuse;
    c3089_fifo_is_refused: "/r/paths/fifo.md" => Refuse;
    c3089_directory_is_refused: "/r/paths/" => Refuse;
}

/// C-3089: every row of the fixture's `cases.tsv` has a test above.
#[test]
fn c3089_every_fixture_case_has_a_test() {
    let tsv = fs::read_to_string(fixture_dir().join("paths").join("cases.tsv"))
        .unwrap_or_else(|error| panic!("{error}"));
    for row in tsv.lines().skip(1).filter(|line| !line.trim().is_empty()) {
        let target = row.split('\t').nth(1).unwrap_or_default();
        assert!(
            CASE_TARGETS.contains(&target),
            "no test for the case {target}"
        );
    }
}
