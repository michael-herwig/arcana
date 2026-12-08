//! The security floor against a served router on a random loopback port,
//! with raw HTTP/1.1 so the `Host` header reaches the server as written.

use std::fmt::Write as _;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

use super::{Clock, Credentials, build, router_with};
use crate::console::{Config, ConsoleState};

struct Live {
    port: u16,
    creds: Arc<Credentials>,
    cancel: CancellationToken,
    _dir: tempfile::TempDir,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

async fn live_clocked(
    allowed: &[&str],
    slots: Option<usize>,
    header_read: Duration,
    clock: Option<Clock>,
) -> Live {
    live_in(
        tempfile::tempdir().unwrap(),
        allowed,
        slots,
        header_read,
        clock,
    )
    .await
}

async fn live_in(
    dir: tempfile::TempDir,
    allowed: &[&str],
    slots: Option<usize>,
    header_read: Duration,
    clock: Option<Clock>,
) -> Live {
    let mut config = Config::new(dir.path(), dir.path());
    config.allowed_hosts = allowed.iter().map(|host| (*host).to_owned()).collect();
    let state = Arc::new(ConsoleState::new(config));
    let listener = super::bind(&state)
        .await
        .unwrap()
        .with_header_read(header_read);
    let port = listener.local_addr().unwrap().port();
    assert_eq!(
        listener.local_addr().unwrap().ip(),
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    );
    let creds = Arc::new(clock.map_or_else(Credentials::new, Credentials::with_clock));
    let app = slots.map_or_else(
        || router_with(Arc::clone(&state), Arc::clone(&creds)),
        |count| {
            build(
                Arc::clone(&state),
                Arc::clone(&creds),
                Arc::new(Semaphore::new(count)),
            )
        },
    );
    let cancel = CancellationToken::new();
    let stop = cancel.clone();
    tokio::spawn(async move {
        tokio::select! {
            _ = axum::serve(listener, app) => {},
            () = stop.cancelled() => {},
        }
    });
    Live {
        port,
        creds,
        cancel,
        _dir: dir,
    }
}

async fn live_with(allowed: &[&str], slots: Option<usize>, header_read: Duration) -> Live {
    live_clocked(allowed, slots, header_read, None).await
}

async fn live() -> Live {
    live_with(&[], None, super::conn::HEADER_READ).await
}

struct Reply {
    status: u16,
    head: String,
    body: String,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().skip(1).find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case(name).then_some(value.trim())
        })
    }
}

async fn send(port: u16, target: &str, headers: &[(&str, &str)], body: &[u8]) -> Reply {
    request(port, "POST", target, headers, body).await
}

async fn get(port: u16, target: &str, headers: &[(&str, &str)]) -> Reply {
    request(port, "GET", target, headers, b"").await
}

async fn request(
    port: u16,
    method: &str,
    target: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Reply {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut head = format!("{method} {target} HTTP/1.1\r\n");
    if !headers
        .iter()
        .any(|(key, _)| key.eq_ignore_ascii_case("host"))
    {
        write!(head, "Host: 127.0.0.1:{port}\r\n").unwrap();
    }
    for (key, value) in headers {
        write!(head, "{key}: {value}\r\n").unwrap();
    }
    write!(head, "Content-Length: {}\r\n\r\n", body.len()).unwrap();
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(body).await;
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw).await;
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    Reply {
        status,
        head: head.to_owned(),
        body: body.to_owned(),
    }
}

const JSON: (&str, &str) = ("Accept", "application/json");

#[tokio::test]
async fn bind_is_ipv4_loopback_and_ipv6_refuses() {
    let live = live().await;
    assert!(TcpStream::connect(("::1", live.port)).await.is_err());
}

#[tokio::test]
async fn a_foreign_host_is_403_policy() {
    let live = live().await;
    for host in [
        "evil.example",
        "evil.example:80",
        "127.0.0.1:1",
        "127.0.0.1",
        "",
    ] {
        let reply = send(live.port, "/inbox", &[("Host", host), JSON], b"").await;
        assert_eq!(reply.status, 403, "Host {host:?}");
        assert!(reply.body.contains("\"policy\""), "{}", reply.body);
    }
}

#[tokio::test]
async fn localhost_and_allowed_hosts_pass_the_host_check() {
    let live = live_with(&["fwd.example:8443"], None, super::conn::HEADER_READ).await;
    let local = format!("localhost:{}", live.port);
    for host in [local.as_str(), "fwd.example:8443"] {
        let reply = send(live.port, "/gate/v1/x", &[("Host", host)], b"").await;
        assert_eq!(reply.status, 503, "Host {host}");
    }
    let reply = send(live.port, "/gate/v1/x", &[("Host", "fwd.example")], b"").await;
    assert_eq!(reply.status, 403);
}

#[tokio::test]
async fn origin_must_equal_http_host_on_browser_routes() {
    let live = live_with(&["fwd.example:8443"], None, super::conn::HEADER_READ).await;
    let same = format!("http://127.0.0.1:{}", live.port);
    let ok = send(live.port, "/inbox", &[("Origin", &same)], b"").await;
    assert_ne!(ok.status, 403);
    for origin in [
        "http://evil.example",
        "null",
        "http://127.0.0.1:1",
        "https://127.0.0.1",
    ] {
        let reply = send(live.port, "/inbox", &[("Origin", origin)], b"").await;
        assert_eq!(reply.status, 403, "Origin {origin}");
    }
    let forwarded = [
        ("Host", "fwd.example:8443"),
        ("Origin", "http://fwd.example:8443"),
    ];
    assert_ne!(send(live.port, "/inbox", &forwarded, b"").await.status, 403);
    let wrong = [("Host", "fwd.example:8443"), ("Origin", &same)];
    assert_eq!(send(live.port, "/inbox", &wrong, b"").await.status, 403);
    // The hook and gate routes are not browser routes: no Origin check.
    let hook = send(
        live.port,
        "/hook/v1/x",
        &[("Origin", "http://evil.example")],
        b"",
    )
    .await;
    assert_ne!(hook.status, 403);
}

#[tokio::test]
async fn the_socket_upgrade_requires_an_origin() {
    let live = live().await;
    assert_eq!(send(live.port, "/ws/v1", &[], b"").await.status, 403);
    let same = format!("http://127.0.0.1:{}", live.port);
    assert_ne!(
        send(live.port, "/ws/v1", &[("Origin", &same)], b"")
            .await
            .status,
        403
    );
}

#[tokio::test]
async fn sec_fetch_site_must_be_same_origin_or_none() {
    let live = live().await;
    for value in ["same-origin", "none"] {
        let reply = send(live.port, "/inbox", &[("Sec-Fetch-Site", value)], b"").await;
        assert_ne!(reply.status, 403, "{value}");
    }
    for value in ["cross-site", "same-site"] {
        let reply = send(live.port, "/inbox", &[("Sec-Fetch-Site", value)], b"").await;
        assert_eq!(reply.status, 403, "{value}");
    }
}

#[tokio::test]
async fn every_response_carries_the_floor_headers() {
    let live = live().await;
    let cases = [
        send(live.port, "/nothing-here", &[], b"").await,
        send(live.port, "/inbox", &[("Host", "evil.example")], b"").await,
        send(live.port, "/gate/v1/consent", &[JSON], b"").await,
    ];
    for reply in &cases {
        assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
        assert_eq!(
            reply.header("cross-origin-resource-policy"),
            Some("same-origin")
        );
        assert_eq!(reply.header("referrer-policy"), Some("no-referrer"));
        assert_eq!(reply.header("cache-control"), Some("no-store"));
    }
}

#[tokio::test]
async fn html_carries_the_exact_csp_and_coop_and_json_does_not() {
    let live = live().await;
    let port = live.port;
    let page = send(port, "/nothing-here", &[("Accept", "text/html")], b"").await;
    let hash = crate::console::diagram::frame::frame_hash().unwrap();
    let expected = format!(
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
         font-src 'self'; connect-src 'self' ws://127.0.0.1:{port} ws://localhost:{port}; \
         base-uri 'none'; form-action 'none'; \
         frame-src http://127.0.0.1:{port}/d/{hash}/frame.html \
         http://localhost:{port}/d/{hash}/frame.html; frame-ancestors 'none'; \
         require-trusted-types-for 'script'; trusted-types hex-morph"
    );
    assert_eq!(
        page.header("content-security-policy"),
        Some(expected.as_str())
    );
    assert_eq!(
        page.header("cross-origin-opener-policy"),
        Some("same-origin")
    );
    let json = send(port, "/nothing-here", &[JSON], b"").await;
    assert_eq!(json.header("content-security-policy"), None);
}

/// An allowed host outside host[:port] never reaches a policy: the HTML page
/// and the frame answer 500 with no body and no CSP, never a page without one.
#[tokio::test]
async fn an_unusable_allowed_host_fails_the_html_closed() {
    let hash = crate::console::diagram::frame::frame_hash().unwrap();
    for host in ["bad host", "a;b", "a.example:80; script-src *", "a\nb", ""] {
        let live = live_with(&[host], None, super::conn::HEADER_READ).await;
        let html = [("Accept", "text/html")];
        let page = get(live.port, "/nothing-here", &html).await;
        assert_eq!(page.status, 500, "page, host {host:?}");
        assert!(
            page.body.is_empty(),
            "page body, host {host:?}: {}",
            page.body
        );
        assert_eq!(page.header("content-security-policy"), None, "{host:?}");
        assert_eq!(page.header("x-content-type-options"), Some("nosniff"));
        assert_eq!(page.header("cache-control"), Some("no-store"));
        let frame = get(live.port, &format!("/d/{hash}/frame.html"), &[]).await;
        assert_eq!(frame.status, 500, "frame, host {host:?}");
        assert!(frame.body.is_empty(), "frame body, host {host:?}");
        assert_eq!(frame.header("content-security-policy"), None, "{host:?}");
        let script = get(live.port, &format!("/d/{hash}/boot.js"), &[]).await;
        assert_eq!(script.status, 200, "a script has no policy: {host:?}");
    }
}

/// Starting the router warms the frame hash off the request path: the 2.9 MB
/// decode never runs on a worker thread that is serving a request.
#[tokio::test]
async fn the_frame_hash_is_warmed_when_the_router_starts() {
    let _live = live().await;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while crate::console::diagram::frame::cached_hash().is_none() {
        assert!(
            std::time::Instant::now() < deadline,
            "the hash was never warmed"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn errors_are_json_or_a_page_naming_the_class() {
    let live = live().await;
    let json = send(live.port, "/gate/v1/consent", &[JSON], b"").await;
    assert_eq!(json.status, 503);
    assert!(
        json.header("content-type")
            .is_some_and(|ty| ty.starts_with("application/json"))
    );
    let body: serde_json::Value = serde_json::from_str(&json.body).unwrap();
    assert_eq!(body["schema_version"], 1);
    assert_eq!(body["error"]["class"], "unavailable");
    assert_eq!(body["error"]["retryable"], true);
    let page = send(
        live.port,
        "/gate/v1/consent",
        &[("Accept", "text/html")],
        b"",
    )
    .await;
    assert_eq!(page.status, 503);
    assert!(
        page.header("content-type")
            .is_some_and(|ty| ty.starts_with("text/html"))
    );
    assert!(page.body.contains("unavailable"), "{}", page.body);
}

#[tokio::test]
async fn request_headers_over_16_kib_are_431() {
    let live = live().await;
    let pad = "a".repeat(17 * 1024);
    let reply = send(live.port, "/inbox", &[("X-Pad", &pad), JSON], b"").await;
    assert_eq!(reply.status, 431);
    assert!(reply.body.contains("invalid_input"), "{}", reply.body);
}

#[tokio::test]
async fn a_hook_body_over_64_kib_is_413_invalid_input() {
    let live = live().await;
    let body = vec![b'x'; 64 * 1024 + 1];
    let secret = live.creds.hook_secret().to_owned();
    let headers = [JSON, ("X-Hex-Hook", secret.as_str())];
    let reply = send(live.port, "/hook/v1/ingest", &headers, &body).await;
    assert_eq!(reply.status, 413);
    assert!(reply.body.contains("invalid_input"), "{}", reply.body);
    let small = send(live.port, "/hook/v1/ingest", &headers, &body[..1024]).await;
    assert_ne!(small.status, 413);
}

#[tokio::test]
async fn a_stalled_header_is_closed_after_the_header_read_time() {
    let live = live_with(&[], None, Duration::from_millis(200)).await;
    let mut stream = TcpStream::connect(("127.0.0.1", live.port)).await.unwrap();
    stream
        .write_all(b"GET /inbox HTTP/1.1\r\nHost: 127.0.0.1\r\n")
        .await
        .unwrap();
    let mut buf = Vec::new();
    let closed = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut buf)).await;
    assert!(closed.is_ok(), "the connection stayed open");
}

#[tokio::test]
async fn a_complete_header_stops_the_header_clock() {
    let live = live_with(&[], None, Duration::from_millis(200)).await;
    let reply = send(
        live.port,
        "/hook/v1/x",
        &[("Content-Type", "application/json")],
        b"",
    )
    .await;
    assert_ne!(reply.status, 0);
    // A slow body after a complete header is not a header stall.
    let mut stream = TcpStream::connect(("127.0.0.1", live.port)).await.unwrap();
    let head = format!(
        "POST /hook/v1/x HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Hex-Hook: {}\r\nContent-Length: 2\r\n\r\n{{",
        live.port,
        live.creds.hook_secret()
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    stream.write_all(b"}").await.unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    assert!(
        String::from_utf8_lossy(&raw).starts_with("HTTP/1.1 404"),
        "{raw:?}"
    );
}

#[tokio::test]
async fn browser_requests_over_the_connection_cap_are_503() {
    let live = live_with(&[], Some(0), super::conn::HEADER_READ).await;
    let cookie = login(&live).await;
    let busy = send(live.port, "/inbox", &[JSON, ("Cookie", &cookie)], b"").await;
    assert_eq!(busy.status, 503);
    assert!(busy.body.contains("unavailable"), "{}", busy.body);
    let gate = send(live.port, "/gate/v1/x", &[JSON], b"").await;
    assert_eq!(
        gate.status, 503,
        "gate is not counted but answers 503 itself"
    );
    let unknown = send(live.port, "/nothing-here", &[JSON], b"").await;
    assert_eq!(
        unknown.status, 404,
        "a request that is not a browser route takes no slot"
    );
}

/// Exchanges a fresh first-hop token and returns the `name=value` cookie pair.
async fn login(live: &Live) -> String {
    let token = live.creds.mint_first_hop();
    let reply = get(live.port, &format!("/auth?t={token}"), &[]).await;
    assert_eq!(reply.status, 303, "{}", reply.body);
    reply
        .header("set-cookie")
        .and_then(|line| line.split(';').next())
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn the_exchange_sets_a_strict_session_cookie_and_redirects() {
    let live = live().await;
    let token = live.creds.mint_first_hop();
    let target = format!("/auth?t={token}&next=/r/docs/a.md%23sec");
    let reply = get(live.port, &target, &[]).await;
    assert_eq!(reply.status, 303);
    assert_eq!(reply.header("location"), Some("/r/docs/a.md#sec"));
    let cookie = reply.header("set-cookie").unwrap();
    let lower = cookie.to_ascii_lowercase();
    assert!(
        cookie.starts_with(&format!("hex_{}=", live.port)),
        "{cookie}"
    );
    for attr in ["httponly", "samesite=strict", "path=/"] {
        assert!(lower.contains(attr), "{attr} in {cookie}");
    }
    assert!(!lower.contains("max-age") && !lower.contains("expires"));
    let pair = cookie.split(';').next().unwrap();
    assert!(pair.split_once('=').unwrap().1.len() >= 43, "{pair}");
    assert_eq!(reply.header("cache-control"), Some("no-store"));
}

#[tokio::test]
async fn the_exchange_without_next_goes_home() {
    let live = live().await;
    let token = live.creds.mint_first_hop();
    let reply = get(live.port, &format!("/auth?t={token}"), &[]).await;
    assert_eq!(reply.header("location"), Some("/"));
}

#[tokio::test]
async fn a_spent_unknown_or_missing_token_is_401_with_the_advice() {
    let live = live().await;
    let token = live.creds.mint_first_hop();
    let target = format!("/auth?t={token}");
    assert_eq!(get(live.port, &target, &[]).await.status, 303);
    let again = get(live.port, &target, &[("Accept", "text/html")]).await;
    assert_eq!(again.status, 401);
    assert!(again.body.contains("hex_console_link"), "{}", again.body);
    assert_eq!(again.header("set-cookie"), None);
    for target in ["/auth?t=nope", "/auth?t=", "/auth", "/auth?next=/"] {
        let reply = get(live.port, target, &[JSON]).await;
        assert_eq!(reply.status, 401, "{target}");
        assert_eq!(reply.header("set-cookie"), None, "{target}");
        assert!(reply.body.contains("hex_console_link"), "{}", reply.body);
    }
}

#[tokio::test]
async fn an_expired_token_is_401_through_the_clock_seam() {
    let base = std::time::Instant::now();
    let offset = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let seen = Arc::clone(&offset);
    let clock: Clock = Arc::new(move || {
        base + Duration::from_secs(seen.load(std::sync::atomic::Ordering::SeqCst))
    });
    let live = live_clocked(&[], None, super::conn::HEADER_READ, Some(clock)).await;
    let late = live.creds.mint_first_hop();
    let fresh = live.creds.mint_first_hop();
    offset.store(120, std::sync::atomic::Ordering::SeqCst);
    let expired = get(live.port, &format!("/auth?t={late}"), &[JSON]).await;
    assert_eq!(expired.status, 401);
    assert!(
        expired.body.contains("hex_console_link"),
        "{}",
        expired.body
    );
    let also = get(live.port, &format!("/auth?t={fresh}"), &[JSON]).await;
    assert_eq!(also.status, 401);
}

#[tokio::test]
async fn a_bad_next_is_400_and_keeps_the_token() {
    let live = live().await;
    let token = live.creds.mint_first_hop();
    for next in [
        "//evil.example/x",
        "https://evil.example/",
        "/%2F/evil.example",
        "javascript:alert(1)",
        "/%0d%0aSet-Cookie:x=1",
        "/%5Cevil.example",
        "evil",
    ] {
        let reply = get(live.port, &format!("/auth?t={token}&next={next}"), &[JSON]).await;
        assert_eq!(reply.status, 400, "next={next}");
        assert_eq!(reply.header("set-cookie"), None, "next={next}");
        assert_eq!(reply.header("location"), None, "next={next}");
    }
    let ok = get(live.port, &format!("/auth?t={token}"), &[]).await;
    assert_eq!(ok.status, 303, "the bad links did not spend the token");
}

#[tokio::test]
async fn a_hostile_next_with_a_fragment_is_still_refused() {
    let live = live().await;
    let token = live.creds.mint_first_hop();
    for next in [
        "//evil.example%23x",
        "/%2F%2Fevil.example%23x",
        "/r/a.md%23x%5Cevil",
        "/r/a.md%23x%0d%0aSet-Cookie:y=1",
        "/r/a.md%23x%00",
        "https://evil.example%23/r/a.md",
    ] {
        let reply = get(live.port, &format!("/auth?t={token}&next={next}"), &[JSON]).await;
        assert_eq!(reply.status, 400, "next={next}");
        assert_eq!(reply.header("set-cookie"), None, "next={next}");
        assert_eq!(reply.header("location"), None, "next={next}");
    }
    let ok = get(live.port, &format!("/auth?t={token}&next=/%23//x"), &[]).await;
    assert_eq!(ok.status, 303, "the refusals did not spend the token");
    assert_eq!(
        ok.header("location"),
        Some("/#//x"),
        "a fragment stays on this origin"
    );
}

#[tokio::test]
async fn next_is_decoded_once_so_an_encoded_hash_is_the_fragment_and_a_double_one_stays_literal() {
    let live = live().await;
    let token = live.creds.mint_first_hop();
    let reply = get(
        live.port,
        &format!("/auth?t={token}&next=%2Fr%2Fdocs%2Fa.md%23sec%2523x"),
        &[],
    )
    .await;
    assert_eq!(reply.header("location"), Some("/r/docs/a.md#sec%23x"));
}

#[tokio::test]
async fn a_thread_link_redirects_to_its_record_at_the_thread_anchor() {
    let dir = tempfile::tempdir().unwrap();
    let record = "docs/a b.md";
    // The record path check asks git whether the file is ignored.
    assert!(
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status()
            .unwrap()
            .success()
    );
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    std::fs::write(dir.path().join(record), "# A\n\nsome text here\n").unwrap();
    let event = serde_json::json!({
        "schema_version": 1, "id": "c01JEB0000000000000000000A",
        "thread": "t01JEB0000000000000000000A", "kind": "comment", "record": record,
        "anchor": {"rev": "r", "proj_version": 1, "block": "none",
            "quote": {"exact": "text", "prefix": "", "suffix": ""}, "pos": {"start": 0, "end": 4}},
        "body": "a comment", "author": "human", "credential": "link", "worktree": "w",
        "branch": "main", "created": "2026-12-05T10:00:00Z"
    });
    let store = crate::console::paths::comments_dir(dir.path(), record);
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(
        store.join("c01JEB0000000000000000000A.json"),
        event.to_string(),
    )
    .unwrap();
    let live = live_in(dir, &[], None, super::conn::HEADER_READ, None).await;
    let cookie = login(&live).await;
    let found = get(
        live.port,
        "/t/t01JEB0000000000000000000A",
        &[("Cookie", &cookie)],
    )
    .await;
    assert_eq!(found.status, 303, "{}", found.body);
    assert_eq!(
        found.header("location"),
        Some("/r/docs/a%20b.md#thread-t01JEB0000000000000000000A")
    );
    let unknown = get(
        live.port,
        "/t/t01JEB0000000000000000000Z",
        &[JSON, ("Cookie", &cookie)],
    )
    .await;
    assert_eq!(unknown.status, 404);
}

#[tokio::test]
async fn read_and_input_routes_need_the_exact_cookie() {
    let live = live().await;
    let cookie = login(&live).await;
    let port = live.port;
    for target in [
        "/",
        "/inbox",
        "/activity",
        "/healthz",
        "/r/docs/a.md",
        "/f/x.svg",
    ] {
        let none = get(port, target, &[JSON]).await;
        assert_eq!(none.status, 401, "{target}");
        assert!(none.body.contains("hex_console_link"), "{}", none.body);
        let with = get(port, target, &[JSON, ("Cookie", &cookie)]).await;
        assert_ne!(with.status, 401, "{target}");
    }
    let (name, value) = cookie.split_once('=').unwrap();
    let flipped: String = value.chars().rev().collect();
    for bad in [
        format!("{name}={flipped}"),
        format!("{name}={value}x"),
        format!("{name}={}", value.chars().skip(1).collect::<String>()),
        format!("{name}="),
        format!("hex_1={value}"),
        value.to_owned(),
    ] {
        assert_eq!(
            get(port, "/", &[("Cookie", &bad)]).await.status,
            401,
            "{bad}"
        );
    }
}

#[tokio::test]
async fn the_socket_upgrade_needs_origin_then_cookie() {
    let live = live().await;
    let same = format!("http://127.0.0.1:{}", live.port);
    assert_eq!(
        get(live.port, "/ws/v1", &[("Origin", &same)]).await.status,
        401
    );
    assert_eq!(get(live.port, "/ws/v1", &[]).await.status, 403);
    let cookie = login(&live).await;
    let with = get(
        live.port,
        "/ws/v1",
        &[("Origin", &same), ("Cookie", &cookie)],
    )
    .await;
    assert_ne!(with.status, 401);
}

#[tokio::test]
async fn foreign_host_stays_403_before_the_credential() {
    let live = live().await;
    let reply = get(live.port, "/inbox", &[("Host", "evil.example"), JSON]).await;
    assert_eq!(reply.status, 403);
    let reply = send(
        live.port,
        "/hook/v1/x",
        &[("Host", "evil.example"), JSON],
        b"",
    )
    .await;
    assert_eq!(reply.status, 403);
}

#[tokio::test]
async fn hook_routes_need_the_secret_and_the_cookie_does_not_stand_in() {
    let live = live().await;
    let cookie = login(&live).await;
    let secret = live.creds.hook_secret().to_owned();
    let short = secret.chars().take(secret.len() - 1).collect::<String>();
    let longer = format!("{secret}0");
    for headers in [
        vec![JSON],
        vec![JSON, ("Cookie", cookie.as_str())],
        vec![JSON, ("X-Hex-Hook", "wrong")],
        vec![JSON, ("X-Hex-Hook", short.as_str())],
        vec![JSON, ("X-Hex-Hook", longer.as_str())],
        vec![JSON, ("X-Hex-Hook", "")],
    ] {
        for target in ["/hook/v1/ingest", "/hook/v1/no-such-endpoint"] {
            let reply = send(live.port, target, &headers, b"{}").await;
            assert_eq!(reply.status, 401, "{target} {headers:?}");
            assert!(reply.body.contains("unauthorized"), "{}", reply.body);
        }
    }
    let right = [JSON, ("X-Hex-Hook", secret.as_str())];
    let unknown = send(live.port, "/hook/v1/no-such-endpoint", &right, b"{}").await;
    assert_eq!(unknown.status, 404);
}

#[tokio::test]
async fn the_hook_secret_does_not_open_read_routes() {
    let live = live().await;
    let secret = live.creds.hook_secret().to_owned();
    let reply = get(
        live.port,
        "/inbox",
        &[JSON, ("X-Hex-Hook", secret.as_str())],
    )
    .await;
    assert_eq!(reply.status, 401);
}

#[tokio::test]
async fn gate_routes_are_503_for_every_method_with_or_without_credentials() {
    let live = live().await;
    let cookie = login(&live).await;
    for method in ["GET", "POST", "PUT", "DELETE"] {
        for headers in [vec![JSON], vec![JSON, ("Cookie", cookie.as_str())]] {
            let reply = request(live.port, method, "/gate/v1/consent", &headers, b"").await;
            assert_eq!(reply.status, 503, "{method}");
            assert!(reply.body.contains("unavailable"), "{}", reply.body);
        }
    }
}

#[tokio::test]
async fn unauthenticated_requests_take_no_connection_slot() {
    let live = live_with(&[], Some(0), super::conn::HEADER_READ).await;
    for target in ["/inbox", "/ws/v1"] {
        let headers: &[(&str, &str)] = if target == "/ws/v1" { &[] } else { &[JSON] };
        let reply = get(live.port, target, headers).await;
        assert_ne!(reply.status, 503, "{target}: refused before the slot");
    }
    let reply = send(live.port, "/hook/v1/x", &[JSON], &vec![b'x'; 70 * 1024]).await;
    assert_eq!(reply.status, 401, "refused before the body is read");
}

// --- /assets, /healthz, /f/, hook routes -----------------------------------------------

#[tokio::test]
async fn assets_are_immutable_for_the_current_hash_only() {
    let live = live().await;
    let url = hex_ui::asset_url("hex.css").unwrap();
    let reply = get(live.port, &url, &[]).await;
    assert_eq!(reply.status, 200);
    assert!(reply.header("cache-control").unwrap().contains("immutable"));
    assert_eq!(reply.header("content-type"), Some("text/css"));
    let stale = url.replace("/assets/", "/assets/0");
    assert_eq!(get(live.port, &stale, &[JSON]).await.status, 404);
    assert_eq!(
        get(live.port, "/assets/x/missing.css", &[JSON])
            .await
            .status,
        404
    );
}

#[tokio::test]
async fn assets_are_sent_as_zstd_to_a_client_that_names_it() {
    let live = live().await;
    let url = hex_ui::asset_url("hex.css").unwrap();
    let plain = get(live.port, &url, &[]).await;
    assert_eq!(plain.header("content-encoding"), None);
    assert_eq!(plain.header("vary"), Some("Accept-Encoding"));
    let packed = get(live.port, &url, &[("Accept-Encoding", "gzip, zstd;q=0.8")]).await;
    assert_eq!(packed.header("content-encoding"), Some("zstd"));
    assert_eq!(packed.header("vary"), Some("Accept-Encoding"));
    let refused = get(live.port, &url, &[("Accept-Encoding", "zstd;q=0")]).await;
    assert_eq!(refused.header("content-encoding"), None);
}

#[tokio::test]
async fn a_client_without_zstd_gets_gzip_and_a_refused_one_gets_none() {
    let live = live().await;
    let url = hex_ui::asset_url("hex.css").unwrap();
    let webkit = get(live.port, &url, &[("Accept-Encoding", "gzip, deflate, br")]).await;
    assert_eq!(webkit.header("content-encoding"), Some("gzip"));
    assert_eq!(webkit.header("vary"), Some("Accept-Encoding"));
    let both = get(live.port, &url, &[("Accept-Encoding", "gzip, zstd")]).await;
    assert_eq!(both.header("content-encoding"), Some("zstd"));
    let zstd_refused = get(
        live.port,
        &url,
        &[("Accept-Encoding", "zstd;q=0, gzip;q=0.5")],
    )
    .await;
    assert_eq!(zstd_refused.header("content-encoding"), Some("gzip"));
    let none = get(live.port, &url, &[("Accept-Encoding", "gzip;q=0")]).await;
    assert_eq!(none.header("content-encoding"), None);
    let star = get(live.port, &url, &[("Accept-Encoding", "*")]).await;
    assert_eq!(star.header("content-encoding"), None);
}

fn offered(value: &str) -> axum::http::HeaderMap {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        axum::http::header::ACCEPT_ENCODING,
        axum::http::HeaderValue::from_str(value).unwrap(),
    );
    headers
}

/// The `*` covers an unlisted coding for `/d/` only, a named refusal beats it,
/// and the `/assets/` negotiation never counts it.
#[test]
fn a_star_offers_a_coding_on_the_frame_route_only() {
    use super::reply::{Coding, frame_coding, negotiate};
    let cases = [
        ("zstd", Some(Coding::Zstd), Some(Coding::Zstd)),
        ("gzip, deflate", Some(Coding::Gzip), Some(Coding::Gzip)),
        ("gzip, zstd;q=0.5", Some(Coding::Zstd), Some(Coding::Zstd)),
        ("zstd;q=0, gzip", Some(Coding::Gzip), Some(Coding::Gzip)),
        ("*", Some(Coding::Zstd), None),
        ("*;q=0", None, None),
        ("zstd;q=0, *", Some(Coding::Gzip), None),
        ("zstd;q=0, gzip;q=0, *", None, None),
        ("deflate, *;q=0.1", Some(Coding::Zstd), None),
        ("br", None, None),
    ];
    for (header, frame, assets) in cases {
        assert!(frame_coding(&offered(header)) == frame, "frame: {header}");
        assert!(negotiate(&offered(header)) == assets, "assets: {header}");
    }
    assert!(frame_coding(&axum::http::HeaderMap::new()).is_none());
}

#[tokio::test]
async fn every_d_reply_varies_and_no_d_route_redirects_or_answers_a_query() {
    let live = live().await;
    let hash = crate::console::diagram::frame::frame_hash().unwrap();
    let wide = "0123456789abcdef".repeat(4);
    // Every target is a 404 with no redirect. Each carries `Vary` (the contract
    // covers every `/d/` reply) except the bare `/d`, which is not under `/d/`.
    let refused = [
        (format!("/d/{hash}/frame.html?x=1"), true),
        (format!("/d/{hash}/boot.js?"), true),
        (format!("/d/{}/frame.html", "0".repeat(16)), true),
        (format!("/d/{}/frame.html", hash.to_uppercase()), true),
        (
            format!(
                "/d/{}/frame.html",
                hash.chars().take(15).collect::<String>()
            ),
            true,
        ),
        (format!("/d/{hash}0/frame.html"), true),
        (format!("/d/{hash}/other.js"), true),
        (format!("/d/{hash}"), true),
        (format!("/d/{wide}.html"), true),
        (format!("/d/{wide}/mermaid.js"), true),
        ("/d/".to_owned(), true),
        ("/d".to_owned(), false),
        ("/d/%2e/frame.html".to_owned(), true),
        ("/d/%2e%2e/frame.html".to_owned(), true),
        (format!("/d/{hash}/%2e%2e/frame.html"), true),
        (format!("/d/{hash}%2fframe.html"), true),
        (format!("/d/{hash}/../frame.html"), true),
        ("/d//frame.html".to_owned(), true),
        (format!("/d/{hash}//frame.html"), true),
        (format!("/d/{hash}/frame.html/"), true),
    ];
    for (target, varies) in refused {
        let accepts: [&[(&str, &str)]; 2] = [&[], &[JSON]];
        for accept in accepts {
            let reply = get(live.port, &target, accept).await;
            assert_eq!(reply.status, 404, "{target}");
            let vary = varies.then_some("Accept-Encoding");
            assert_eq!(reply.header("vary"), vary, "{target}");
            assert_eq!(reply.header("location"), None, "{target}");
        }
    }
    let ok = get(live.port, &format!("/d/{hash}/boot.js"), &[]).await;
    assert_eq!(ok.status, 200);
    assert_eq!(ok.header("vary"), Some("Accept-Encoding"));
}

#[tokio::test]
async fn a_gzip_body_decodes_to_the_page_and_is_cached_per_coding() {
    use std::io::Read as _;

    use axum::response::IntoResponse as _;
    let page = "<!doctype html><title>x</title>".repeat(200);
    let gzip = Some(super::reply::Coding::Gzip);
    let zstd = Some(super::reply::Coding::Zstd);
    for _ in 0..2 {
        let response = axum::response::Html(page.clone()).into_response();
        let packed = super::reply::encode(response, gzip, "/assets/test-gzip.html").await;
        assert_eq!(packed.headers()["content-encoding"], "gzip");
        let bytes = axum::body::to_bytes(packed.into_body(), usize::MAX)
            .await
            .unwrap();
        assert!(bytes.len() < page.len());
        let mut plain = String::new();
        flate2::read::GzDecoder::new(&bytes[..])
            .read_to_string(&mut plain)
            .unwrap();
        assert_eq!(plain, page);
    }
    let response = axum::response::Html(page.clone()).into_response();
    let packed = super::reply::encode(response, zstd, "/assets/test-gzip.html").await;
    assert_eq!(packed.headers()["content-encoding"], "zstd");
    let bytes = axum::body::to_bytes(packed.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(zstd::decode_all(&bytes[..]).unwrap(), page.as_bytes());
}

#[tokio::test]
async fn an_encoded_body_decodes_to_the_page() {
    use axum::response::IntoResponse as _;
    let page = "<!doctype html><title>x</title>".repeat(200);
    let response = axum::response::Html(page.clone()).into_response();
    let packed =
        super::reply::encode(response, Some(super::reply::Coding::Zstd), "/r/plan.md").await;
    assert_eq!(packed.headers()["content-encoding"], "zstd");
    let bytes = axum::body::to_bytes(packed.into_body(), usize::MAX)
        .await
        .unwrap();
    assert!(bytes.len() < page.len());
    assert_eq!(zstd::decode_all(&bytes[..]).unwrap(), page.as_bytes());
}

#[tokio::test]
async fn healthz_reports_the_session_from_session_info() {
    let live = live().await;
    let cookie = login(&live).await;
    let reply = get(live.port, "/healthz", &[JSON, ("Cookie", &cookie)]).await;
    assert_eq!(reply.status, 200);
    let body: serde_json::Value = serde_json::from_str(&reply.body).unwrap();
    assert_eq!(body["schema_version"], 1);
    assert_eq!(body["server_id"].as_str().unwrap().len(), 26);
    assert!(body["session_id"].is_null());
    assert!(body["last_hook_seen"].is_null());
    assert_eq!(body["read_only"], false);
    assert_eq!(body["ingest_dropped"], 0);
    assert_eq!(body["idle_rung"], "none");
    assert_eq!(body["gate"]["state"], "disabled");
    assert_eq!(body["gate"]["reason"], "disabled");
}

#[tokio::test]
async fn the_hook_ingest_route_checks_credential_size_and_body_before_ingest() {
    let live = live().await;
    let secret = live.creds.hook_secret().to_owned();
    let hook = [("X-Hex-Hook", secret.as_str()), JSON];
    assert_eq!(
        send(live.port, "/hook/v1/ingest", &[JSON], b"{}")
            .await
            .status,
        401
    );
    let bad = send(live.port, "/hook/v1/ingest", &hook, b"not json").await;
    assert_eq!(bad.status, 400);
    let big = vec![b'x'; super::HOOK_BODY_MAX + 1];
    assert_eq!(
        send(live.port, "/hook/v1/ingest", &hook, &big).await.status,
        413
    );
    assert_eq!(
        send(live.port, "/hook/v1/nope", &hook, b"{}").await.status,
        404
    );
    assert_eq!(get(live.port, "/hook/v1/ingest", &hook).await.status, 404);
}

#[cfg(not(feature = "test-seams"))]
#[tokio::test]
async fn the_paired_item_route_is_404_in_a_default_build() {
    let live = live().await;
    let secret = live.creds.hook_secret().to_owned();
    let hook = [("X-Hex-Hook", secret.as_str()), JSON];
    let reply = send(live.port, "/hook/v1/test/paired-item", &hook, b"{}").await;
    assert_eq!(reply.status, 404);
}

#[cfg(feature = "test-seams")]
#[tokio::test]
async fn the_paired_item_route_needs_the_hook_secret_with_the_feature() {
    let live = live().await;
    let reply = send(live.port, "/hook/v1/test/paired-item", &[JSON], b"{}").await;
    assert_eq!(reply.status, 401);
}

#[cfg(unix)]
mod paths {
    use std::fs;
    use std::path::Path;

    use super::*;

    fn copy_tree(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap().flatten() {
            let (src, dst) = (entry.path(), to.join(entry.file_name()));
            let kind = entry.file_type().unwrap();
            if kind.is_symlink() {
                std::os::unix::fs::symlink(fs::read_link(&src).unwrap(), &dst).unwrap();
            } else if kind.is_dir() {
                copy_tree(&src, &dst);
            } else {
                fs::copy(&src, &dst).unwrap();
            }
        }
    }

    fn git(dir: &Path, args: &[&str]) {
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    /// The fixture tree plus the cases git cannot store: a git repository, an
    /// `.md` file under `.git/`, a git-ignored file and a FIFO.
    async fn repo_live() -> Live {
        let dir = tempfile::tempdir().unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/console/paths");
        copy_tree(&fixtures, &dir.path().join("paths"));
        git(dir.path(), &["init", "-q"]);
        fs::write(dir.path().join(".gitignore"), "paths/ignored.md\n").unwrap();
        fs::write(dir.path().join("paths/ignored.md"), "# ignored\n").unwrap();
        fs::write(dir.path().join(".git/notes.md"), "# inside .git\n").unwrap();
        let fifo = dir.path().join("paths/fifo.md");
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .unwrap()
                .success()
        );
        fs::create_dir(dir.path().join("paths/dir.md")).unwrap();
        fs::write(
            dir.path().join("paths/huge.png"),
            vec![0_u8; 5 * 1024 * 1024 + 1],
        )
        .unwrap();
        fs::write(dir.path().join("paths/small.png"), [0x89, b'P', b'N', b'G']).unwrap();
        live_in(dir, &[], None, super::super::conn::HEADER_READ, None).await
    }

    #[derive(Clone, Copy)]
    enum Expect {
        Allow,
        Refuse,
        NotFound,
    }

    async fn check(target: &str, expect: Expect) {
        let live = repo_live().await;
        let cookie = login(&live).await;
        let reply = get(live.port, target, &[JSON, ("Cookie", &cookie)]).await;
        match expect {
            Expect::Allow => assert_eq!(reply.status, 200, "{target}: {}", reply.body),
            Expect::NotFound => assert_eq!(reply.status, 404, "{target}"),
            Expect::Refuse => {
                assert!(
                    matches!(reply.status, 400 | 403 | 404),
                    "{target}: {}",
                    reply.status
                );
                assert!(!reply.body.contains("Fixture"), "{target} leaked content");
            }
        }
    }

    macro_rules! cases {
        ($($name:ident: $target:expr => $expect:ident;)*) => {
            $(
                #[tokio::test]
                async fn $name() {
                    check($target, Expect::$expect).await;
                }
            )*
            const TARGETS: &[&str] = &[$($target),*];
        };
    }

    cases! {
        regular_md_under_root_is_served: "/r/paths/ok.md" => Allow;
        nested_regular_md_is_served: "/r/paths/sub/nested.md" => Allow;
        image_is_served_by_extension: "/f/paths/pic.svg" => Allow;
        non_md_record_is_refused: "/r/paths/notes.txt" => Refuse;
        non_image_file_is_refused: "/f/paths/notes.txt" => Refuse;
        encoded_dot_dot_is_refused: "/r/paths/%2e%2e/ok.md" => Refuse;
        dot_dot_segment_is_refused: "/r/paths/../ok.md" => Refuse;
        encoded_separator_is_refused: "/r/paths%2Fok.md" => Refuse;
        encoded_backslash_is_refused: "/r/paths%5Cok.md" => Refuse;
        backslash_is_refused: "/r/paths\\ok.md" => Refuse;
        nul_is_refused: "/r/paths/ok.md%00" => Refuse;
        ntfs_stream_colon_is_refused: "/r/paths/ok.md::$DATA" => Refuse;
        colon_segment_is_refused: "/r/paths/C:/ok.md" => Refuse;
        eight_dot_three_name_is_refused: "/r/PATHS~1/ok.md" => Refuse;
        empty_segment_is_refused: "/r/paths//ok.md" => Refuse;
        double_encoded_dot_dot_is_decoded_once: "/r/%252e%252e/ok.md" => NotFound;
        symlink_to_a_file_is_refused: "/r/paths/link-to-ok.md" => Refuse;
        symlink_out_of_the_root_is_refused: "/r/paths/link-outside.md" => Refuse;
        path_through_a_symlinked_directory_is_refused: "/r/paths/link-dir/nested.md" => Refuse;
        symlink_image_is_refused: "/f/paths/link-pic.svg" => Refuse;
        missing_file_is_not_found: "/r/paths/missing.md" => NotFound;
        git_dir_file_is_refused: "/r/.git/HEAD" => Refuse;
        md_under_git_dir_is_refused: "/r/.git/notes.md" => Refuse;
        git_ignored_file_is_refused: "/r/paths/ignored.md" => Refuse;
        fifo_is_refused: "/r/paths/fifo.md" => Refuse;
        directory_is_refused: "/r/paths/" => Refuse;
        directory_named_md_is_refused: "/r/paths/dir.md" => Refuse;
    }

    #[test]
    fn every_fixture_case_has_a_test() {
        let tsv = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/console/paths/cases.tsv"),
        )
        .unwrap();
        for row in tsv.lines().skip(1).filter(|line| !line.trim().is_empty()) {
            let target = row.split('\t').nth(1).unwrap();
            assert!(TARGETS.contains(&target), "no test for {target}");
        }
    }

    #[tokio::test]
    async fn an_allowed_record_never_returns_its_file_content() {
        let live = repo_live().await;
        let cookie = login(&live).await;
        let reply = get(live.port, "/r/paths/ok.md", &[("Cookie", &cookie)]).await;
        assert!(
            reply
                .header("content-type")
                .unwrap()
                .starts_with("text/html")
        );
        assert!(reply.header("content-security-policy").is_some());
    }

    #[tokio::test]
    async fn files_carry_their_type_and_svg_is_sandboxed() {
        let live = repo_live().await;
        let cookie = login(&live).await;
        let png = get(live.port, "/f/paths/small.png", &[("Cookie", &cookie)]).await;
        assert_eq!(png.status, 200);
        assert_eq!(png.header("content-type"), Some("image/png"));
        assert_eq!(png.header("content-security-policy"), None);
        let svg = get(live.port, "/f/paths/pic.svg", &[("Cookie", &cookie)]).await;
        assert_eq!(svg.header("content-type"), Some("image/svg+xml"));
        assert_eq!(svg.header("content-security-policy"), Some("sandbox"));
    }

    #[tokio::test]
    async fn a_file_over_5_mib_is_403_policy() {
        let live = repo_live().await;
        let cookie = login(&live).await;
        let reply = get(live.port, "/f/paths/huge.png", &[JSON, ("Cookie", &cookie)]).await;
        assert_eq!(reply.status, 403);
        assert!(reply.body.contains("policy"), "{}", reply.body);
    }
}
