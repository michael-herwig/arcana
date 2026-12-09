//! Contract tests of the typed views and chrome pages, driven against the
//! built `hex mcp` process: the pages a browser gets for the fixture records,
//! their markup against T3's gallery fragments, and `record.changed` over
//! the socket.
//!
//! Contracts: C-3006, C-3011, C-3013, C-3014, C-3015 (needs-you), C-3017,
//! C-3021 (thread words), C-3033 (`record.changed`), C-3050 (inbox rows),
//! C-3062, C-3097 (server markup), C-3099 (HTML size), the carried items 2,
//! 3, 4 and 7 of the T3 review, and the `data-hex-credential` marker.

#![expect(
    clippy::indexing_slicing,
    clippy::format_push_string,
    reason = "test helpers index and slice buffers they just parsed"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Message, WebSocket};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{Server, TempRepo, crate_dir};

const PLAN: &str = ".agents/plans/plan_pipelines.md";
const LEGACY: &str = ".agents/plans/plan_legacy_wp.md";
const NO_TABLES: &str = ".agents/plans/plan_no_tables.md";
const LARGEST: &str = ".agents/plans/plan_largest_real.md";
const ADR: &str = ".agents/adrs/adr_0099_options.md";
const MISPLACED: &str = ".agents/adrs/adr_0098_misplaced_plan.md";
const DISCUSSION: &str = ".agents/discussions/tagged.md";
const GOAL: &str = ".agents/goals/goal.md";
const RESEARCH: &str = ".agents/research/research_expired.md";
const SPEC: &str = ".agents/specs/spec_console.md";
const GENERIC: &str = "docs/generic.md";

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

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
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

fn request(port: u16, target: &str, headers: &[(&str, &str)]) -> Resp {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .unwrap_or_else(|error| panic!("connect to the console: {error}"));
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap_or_else(|error| panic!("{error}"));
    let mut head =
        format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    for (key, value) in headers {
        head.push_str(&format!("{key}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream
        .write_all(head.as_bytes())
        .unwrap_or_else(|error| panic!("{error}"));
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let split = raw
        .windows(4)
        .position(|quad| quad == b"\r\n\r\n")
        .unwrap_or_else(|| {
            panic!(
                "no HTTP response head in {:?}",
                String::from_utf8_lossy(&raw)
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
    let chunked = headers.iter().any(|(key, value)| {
        key.eq_ignore_ascii_case("transfer-encoding") && value.eq_ignore_ascii_case("chunked")
    });
    let body = raw[split + 4..].to_vec();
    Resp {
        status,
        headers,
        body: if chunked { dechunk(&body) } else { body },
    }
}

fn start(repo: TempRepo, flags: &[&str]) -> Live {
    let server = Server::start(&repo, flags).unwrap_or_else(|error| panic!("{error}"));
    Live { repo, server }
}

fn fixture_repo() -> TempRepo {
    let repo = TempRepo::new();
    repo.copy_fixtures();
    repo.commit_all("console fixtures");
    repo
}

fn login(live: &Live) -> String {
    let url = live
        .server
        .first_hop_url()
        .unwrap_or_else(|error| panic!("{error}"));
    let target = url.strip_prefix(&live.server.base_url()).unwrap_or(&url);
    let resp = request(live.server.port(), target, &[]);
    assert_eq!(
        resp.status,
        303,
        "the first-hop exchange redirects: {}",
        resp.text()
    );
    resp.headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("set-cookie"))
        .and_then(|(_, line)| line.split(';').next())
        .unwrap_or_else(|| panic!("no Set-Cookie in {:?}", resp.headers))
        .to_owned()
}

/// A started server over the fixtures and its session cookie.
fn session() -> (Live, String) {
    let live = start(fixture_repo(), &[]);
    let cookie = login(&live);
    (live, cookie)
}

fn page(live: &Live, cookie: &str, target: &str) -> String {
    let resp = request(
        live.server.port(),
        target,
        &[("Cookie", cookie), ("Accept", "text/html")],
    );
    assert_eq!(resp.status, 200, "{target}: {}", resp.text());
    resp.text()
}

fn record_page(live: &Live, cookie: &str, path: &str) -> String {
    page(live, cookie, &format!("/r/{path}"))
}

// --- a small HTML reader --------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Tag {
    name: String,
    attrs: BTreeMap<String, String>,
}

impl Tag {
    /// The element's state: its `state` attribute, else `data-s`, else empty.
    fn state(&self) -> String {
        self.attrs
            .get("state")
            .or_else(|| self.attrs.get("data-s"))
            .cloned()
            .unwrap_or_default()
    }

    fn shape(&self) -> (String, String, BTreeSet<String>) {
        // The gallery fragments carry no block, key or step ids, no comment-target markers
        // and no stored prefs, and the renderer writes a plan's mermaid `hex-diagram`
        // without the gallery's caption.
        let names = self
            .attrs
            .keys()
            .filter(|name| {
                let ignored = matches!(
                    name.as_str(),
                    "id" | "data-block"
                        | "data-key"
                        | "data-prefs"
                        | "data-step"
                        | "data-c"
                        | "data-c-for"
                        | "data-c-skip"
                );
                let caption = self.name == "hex-diagram" && name.as_str() == "caption";
                !(ignored || caption)
            })
            .cloned()
            .collect();
        (self.name.clone(), self.state(), names)
    }
}

/// Every opening tag whose name starts with `prefix`, with its attributes.
fn tags_with_prefix(html: &str, prefix: &str) -> Vec<Tag> {
    let chars: Vec<char> = html.chars().collect();
    let needle: Vec<char> = format!("<{prefix}").chars().collect();
    let mut out = Vec::new();
    let mut at = 0;
    while at + needle.len() <= chars.len() {
        if chars[at..at + needle.len()] != needle[..] {
            at += 1;
            continue;
        }
        let mut i = at + 1;
        let mut name = String::new();
        while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '>' && chars[i] != '/' {
            name.push(chars[i]);
            i += 1;
        }
        let mut attrs = BTreeMap::new();
        while i < chars.len() && chars[i] != '>' {
            if chars[i].is_whitespace() || chars[i] == '/' {
                i += 1;
                continue;
            }
            let mut key = String::new();
            while i < chars.len()
                && !chars[i].is_whitespace()
                && !matches!(chars[i], '=' | '>' | '/')
            {
                key.push(chars[i]);
                i += 1;
            }
            let mut value = String::new();
            if i < chars.len() && chars[i] == '=' {
                i += 1;
                if i < chars.len() && matches!(chars[i], '"' | '\'') {
                    let quote = chars[i];
                    i += 1;
                    while i < chars.len() && chars[i] != quote {
                        value.push(chars[i]);
                        i += 1;
                    }
                    i += 1;
                } else {
                    while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '>' {
                        value.push(chars[i]);
                        i += 1;
                    }
                }
            }
            attrs.insert(key, value);
        }
        out.push(Tag { name, attrs });
        at = i;
    }
    out
}

fn hex_tags(html: &str) -> Vec<Tag> {
    tags_with_prefix(html, "hex-")
}

/// The values of attribute `attr` on every tag of the page (any tag).
fn attr_values(html: &str, attr: &str) -> Vec<String> {
    let needle = format!(" {attr}=\"");
    html.match_indices(&needle)
        .filter_map(|(at, _)| {
            let rest = html.get(at + needle.len()..)?;
            Some(rest.split('"').next()?.to_owned())
        })
        .collect()
}

fn has_id(html: &str, id: &str) -> bool {
    html.contains(&format!("id=\"{id}\""))
}

fn gallery_tags() -> Vec<Tag> {
    let dir = crate_dir().join("..").join("hex-ui").join("gallery");
    let mut tags = Vec::new();
    for entry in fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .flatten()
    {
        // `/gallery` is served with the socket, so `{{ws}}` expands to its attribute.
        let text = fs::read_to_string(entry.path())
            .unwrap_or_default()
            .replace("{{ws}}", " data-ws=\"/ws/v1\"");
        tags.extend(hex_tags(&text));
    }
    tags
}

fn sha8(text: &str) -> String {
    let collapsed: Vec<&str> = text.split_whitespace().collect();
    let digest = Sha256::digest(collapsed.join(" ").as_bytes());
    hex_of(digest.get(..4).unwrap_or_default())
}

// --- a blocking WebSocket client -------------------------------------------------------

type Ws = WebSocket<TcpStream>;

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

fn ws_connect(live: &Live, cookie: &str) -> Ws {
    let port = live.server.port();
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap_or_else(|error| panic!("{error}"));
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap_or_else(|error| panic!("{error}"));
    let mut req = format!("ws://127.0.0.1:{port}/ws/v1")
        .into_client_request()
        .unwrap_or_else(|error| panic!("{error}"));
    let headers = req.headers_mut();
    for (name, value) in [
        ("Cookie", cookie.to_owned()),
        ("Origin", format!("http://127.0.0.1:{port}")),
        ("Sec-WebSocket-Protocol", "hex.console.v1".to_owned()),
    ] {
        headers.insert(
            name,
            value.parse().unwrap_or_else(|error| panic!("{error}")),
        );
    }
    let (socket, _) = tokio_tungstenite::tungstenite::client(req, stream)
        .unwrap_or_else(|error| panic!("the upgrade is accepted: {error}"));
    socket
}

fn ws_send(ws: &mut Ws, frame: &Value) {
    ws.send(Message::text(frame.to_string()))
        .unwrap_or_else(|error| panic!("{error}"));
}

fn ws_recv(ws: &mut Ws) -> Value {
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

/// Reads frames until one has `type` equal to `ty`.
fn ws_until(ws: &mut Ws, ty: &str) -> Value {
    loop {
        let frame = ws_recv(ws);
        if frame["type"] == ty {
            return frame;
        }
    }
}

fn ws_hello(ws: &mut Ws, subscriptions: &[Value]) {
    let welcome = ws_recv(ws);
    assert_eq!(welcome["type"], "welcome");
    ws_send(
        ws,
        &json!({
            "schema_version": 1,
            "id": ulid(1),
            "type": "hello",
            "data": {"subscriptions": subscriptions, "pending_actions": []}
        }),
    );
}

// --- C-3097 / T5P9.1: markup equals the gallery fragments -----------------------------

/// C-3097, C-3006: every element and state the server emits appears in T3's
/// gallery with the same attribute names.
#[test]
fn c3097_server_markup_has_the_shape_of_the_gallery_fragments() {
    let (live, cookie) = session();
    let gallery: BTreeSet<_> = gallery_tags().iter().map(Tag::shape).collect();
    let mut pages = vec![
        PLAN, LEGACY, NO_TABLES, ADR, MISPLACED, DISCUSSION, GOAL, RESEARCH, SPEC, GENERIC,
    ]
    .into_iter()
    .map(|path| (path.to_owned(), record_page(&live, &cookie, path)))
    .collect::<Vec<_>>();
    for chrome in ["/", "/records", "/inbox", "/activity"] {
        pages.push((chrome.to_owned(), page(&live, &cookie, chrome)));
    }
    let mut checked = 0;
    for (name, html) in &pages {
        for tag in hex_tags(html) {
            assert!(
                gallery.contains(&tag.shape()),
                "{name}: <{} state={:?}> with attributes {:?} has no gallery fragment",
                tag.name,
                tag.state(),
                tag.attrs.keys().collect::<Vec<_>>()
            );
            checked += 1;
        }
    }
    assert!(checked > 20, "the pages carry components: {checked}");
}

/// C-3097: every top-level block carries a unique `data-block`, and every
/// interactive element a `data-key`.
#[test]
fn c3097_blocks_and_controls_carry_stable_keys() {
    let (live, cookie) = session();
    for path in [PLAN, ADR, DISCUSSION, SPEC, GENERIC, "hostile/hostile.md"] {
        let html = record_page(&live, &cookie, path);
        let blocks = attr_values(&html, "data-block");
        assert!(!blocks.is_empty(), "{path}: no data-block");
        let unique: BTreeSet<_> = blocks.iter().collect();
        assert_eq!(
            unique.len(),
            blocks.len(),
            "{path}: duplicate block keys {blocks:?}"
        );
        for tag in hex_tags(&html) {
            if matches!(
                tag.name.as_str(),
                "hex-button" | "hex-choice" | "hex-decision"
            ) {
                assert!(
                    tag.attrs.contains_key("data-key"),
                    "{path}: <{}> without data-key",
                    tag.name
                );
            }
        }
    }
    let spec = record_page(&live, &cookie, SPEC);
    assert!(
        attr_values(&spec, "data-block")
            .iter()
            .any(|key| key == "c-001"),
        "a heading's block key is its anchor id"
    );
}

/// C-3097: `hex-status` is an empty polite live region outside every morphed block.
#[test]
fn c3097_hex_status_is_an_empty_live_region_outside_blocks() {
    let (live, cookie) = session();
    let html = record_page(&live, &cookie, PLAN);
    let status = hex_tags(&html)
        .into_iter()
        .find(|tag| tag.name == "hex-status")
        .unwrap_or_else(|| panic!("no hex-status"));
    assert_eq!(
        status.attrs.get("aria-live").map(String::as_str),
        Some("polite")
    );
    assert_eq!(
        status.attrs.get("aria-atomic").map(String::as_str),
        Some("true")
    );
    let at = html.find("<hex-status").unwrap_or_default();
    let rest = html.get(at..).unwrap_or_default();
    let end = rest.find("</hex-status>").unwrap_or_default();
    let inner = rest
        .get(rest.find('>').unwrap_or_default() + 1..end)
        .unwrap_or_default();
    assert!(
        inner.trim().is_empty(),
        "empty in the initial HTML: {inner:?}"
    );
    assert!(
        !status.attrs.contains_key("data-block"),
        "the live region is not itself a morphed block"
    );
    assert_eq!(
        html.matches("<hex-status").count(),
        1,
        "one live region per page"
    );
}

/// C-3062, C-3006: the session page carries `data-hex-credential="link"`, and
/// no `data-hex-gate`.
#[test]
fn c3006_session_pages_carry_the_credential_marker() {
    let (live, cookie) = session();
    for target in ["/", "/inbox", "/activity", &format!("/r/{PLAN}")] {
        let html = page(&live, &cookie, target);
        assert!(html.contains("data-hex-credential=\"link\""), "{target}");
        assert!(
            !html.contains("data-hex-gate"),
            "{target}: the link session is not gated"
        );
    }
}

// --- typed views ------------------------------------------------------------------------

/// C-3011: the common view: header, contents, the worktree path, records
/// served as text/html with `data-rev` for the socket handoff (C-3032).
#[test]
fn c3011_the_common_view_has_header_contents_and_rev() {
    let (live, cookie) = session();
    let html = record_page(&live, &cookie, GENERIC);
    assert!(
        hex_tags(&html)
            .iter()
            .any(|tag| tag.name == "hex-record-header")
    );
    assert!(html.contains("untyped"), "C-3010: the generic pill");
    assert!(html.contains("A generic file"));
    assert!(
        !attr_values(&html, "data-rev").is_empty(),
        "data-rev for the record topic"
    );
    let bytes = fs::read(live.repo.root().join(GENERIC)).unwrap_or_default();
    let rev = hex_of(&Sha256::digest(&bytes));
    assert!(
        attr_values(&html, "data-rev").contains(&rev),
        "the rev is the SHA-256 of the bytes"
    );
}

/// C-3013, C-3012: the plan view: header fields, pipeline rows `pipe-<id lower>`,
/// steps `step-p1-2`, C- and S-cards, the clarification marker as an important callout.
#[test]
fn c3013_the_plan_view_has_pipelines_steps_cards_and_the_marker() {
    let (live, cookie) = session();
    let html = record_page(&live, &cookie, PLAN);
    for id in [
        "pipe-p1",
        "pipe-p2",
        "pipe-p3",
        "step-p1-1",
        "step-p1-2",
        "step-p2-1",
        "c-001",
        "c-002",
        "s-001",
    ] {
        assert!(has_id(&html, id), "missing id {id}");
    }
    for field in ["executing", "high", "2026-12-05"] {
        assert!(html.contains(field), "header field {field}");
    }
    assert!(
        html.contains("/hex-execute .agents/plans/plan_pipelines.md"),
        "Next"
    );
    let callouts: Vec<Tag> = hex_tags(&html)
        .into_iter()
        .filter(|tag| tag.name == "hex-callout")
        .collect();
    assert!(
        callouts
            .iter()
            .any(|tag| tag.attrs.values().any(|value| value == "important")),
        "the clarification marker is a hex-callout of kind important: {callouts:?}"
    );
    assert!(html.contains("which port does the console bind"));
}

/// C-3013, C-3015: pipeline and step states follow the table and the ticked boxes.
#[test]
fn c3015_pipeline_and_step_states_show_in_the_plan_view() {
    let (live, cookie) = session();
    let html = record_page(&live, &cookie, PLAN);
    let pills: Vec<Tag> = hex_tags(&html)
        .into_iter()
        .filter(|tag| tag.name == "hex-pill")
        .collect();
    let states: BTreeSet<String> = pills.iter().map(Tag::state).collect();
    for wanted in ["done", "pending"] {
        assert!(
            states.contains(wanted) || states.contains("merged"),
            "state {wanted} in {states:?}"
        );
    }
    let step = html.find("id=\"step-p2-1\"").unwrap_or_default();
    let row = html.get(step..step.saturating_add(600)).unwrap_or_default();
    assert!(
        row.contains("checked") || row.contains("done"),
        "the ticked box is done: {row}"
    );
}

/// C-3014: a legacy `| WP |` plan gets view-only rows `pipe-wp-6`; unknown status is `info`.
#[test]
fn c3014_a_legacy_wp_plan_renders_its_rows() {
    let (live, cookie) = session();
    let html = record_page(&live, &cookie, LEGACY);
    for id in ["pipe-wp-1", "pipe-wp-6", "pipe-wp-3"] {
        assert!(has_id(&html, id), "missing {id}");
    }
    assert!(html.contains("C-701") || html.contains("c-701"));
}

/// C-3014: a plan with neither table shows the pill "no pipeline table" and no DAG.
#[test]
fn c3014_a_plan_without_tables_has_no_dag() {
    let (live, cookie) = session();
    let html = record_page(&live, &cookie, NO_TABLES);
    assert!(html.contains("no pipeline table"));
    assert!(!html.contains("<hex-dag"), "no DAG");
    assert!(!html.contains("id=\"pipe-"));
}

/// C-3016, C-3013: `/r/<plan>/dag` is an SVG with link nodes named `<id> <title>, <state>`, a critical-path
/// label, and the same bytes every time.
#[test]
fn c3016_the_dag_page_is_deterministic_with_named_nodes() {
    let (live, cookie) = session();
    let first = page(&live, &cookie, &format!("/r/{PLAN}/dag"));
    let second = page(&live, &cookie, &format!("/r/{PLAN}/dag"));
    assert_eq!(first, second, "same input, same bytes");
    assert!(first.contains("<svg"));
    assert!(
        first.contains("P3") && first.contains(", pending"),
        "node names carry the state"
    );
    assert!(
        first.to_ascii_lowercase().contains("critical"),
        "a text label for the critical path"
    );
}

/// C-3013: `/r/<plan>/step/<id>` and `/r/<plan>/threads` render; an unknown step is 404.
#[test]
fn c3013_step_and_thread_pages_exist() {
    let (live, cookie) = session();
    let step = page(&live, &cookie, &format!("/r/{PLAN}/step/P1.2"));
    assert!(step.contains("Render the header"));
    let threads = page(&live, &cookie, &format!("/r/{PLAN}/threads"));
    assert!(hex_tags(&threads).iter().any(|tag| tag.name == "hex-shell"));
    let missing = request(
        live.server.port(),
        &format!("/r/{PLAN}/step/P9.9"),
        &[("Cookie", &cookie), ("Accept", "application/json")],
    );
    assert_eq!(missing.status, 404);
}

/// C-3017: an ADR shows its status pill, options as anchored cards and the chosen one marked.
#[test]
fn c3017_the_adr_view_has_options_and_a_status_pill() {
    let (live, cookie) = session();
    let html = record_page(&live, &cookie, ADR);
    assert!(has_id(&html, "option-2"), "the explicit {{#option-2}} id");
    assert!(has_id(&html, "option-1") && has_id(&html, "option-3"));
    assert!(html.contains("Proposed"));
    assert!(html.contains("fixture"), "Deciders");
    assert!(
        has_id(&html, "c-3022"),
        "the C-3022 heading target of the plan's link"
    );
}

/// C-3010, C-3017: a plan in the ADR home shows the pill "unexpected location".
#[test]
fn c3010_a_misplaced_record_shows_unexpected_location() {
    let (live, cookie) = session();
    let html = record_page(&live, &cookie, MISPLACED);
    assert!(html.contains("unexpected location"));
}

/// C-3017: discussion items are rows with status and origin pills; an untagged item shows
/// `tentative`; item ids are `item-<section slug>-<h8>` (C-3012).
#[test]
fn c3017_the_discussion_view_shows_tagged_and_untagged_items() {
    let (live, cookie) = session();
    let html = record_page(&live, &cookie, DISCUSSION);
    for word in ["settled", "tentative", "open", "human", "agent", "recon"] {
        assert!(html.contains(word), "pill {word}");
    }
    let tagged = format!("item-requirements-{}", sha8("The console never polls."));
    let untagged = format!(
        "item-requirements-{}",
        sha8("An untagged bullet reads as tentative.")
    );
    assert!(has_id(&html, &tagged), "{tagged}");
    assert!(has_id(&html, &untagged), "{untagged}");
}

/// C-3017, C-3012: a goal's criteria are `dod-<n>` rows with progress.
#[test]
fn c3017_the_goal_view_is_a_progress_list() {
    let (live, cookie) = session();
    let html = record_page(&live, &cookie, GOAL);
    assert!(has_id(&html, "dod-1") && has_id(&html, "dod-2"));
    assert!(html.contains("Fixtures exist"));
}

/// C-3017: a research record past its `Expires` date shows an `expired` pill.
#[test]
fn c3017_expired_research_shows_the_expired_pill() {
    let (live, cookie) = session();
    let html = record_page(&live, &cookie, RESEARCH);
    let labelled = html.match_indices("<hex-pill").any(|(at, _)| {
        let pill = html
            .get(at..)
            .and_then(|rest| rest.split("</hex-pill>").next())
            .unwrap_or_default();
        let label = pill.split_once('>').map_or("", |(_, label)| label.trim());
        label == "expired"
            && tags_with_prefix(pill, "hex-pill")
                .iter()
                .any(|tag| tag.state() == "parked")
    });
    assert!(labelled, "a hex-pill labelled expired in state parked");
}

/// C-3017, C-3012: each C- or S- heading of a spec is a card.
#[test]
fn c3017_the_spec_view_has_a_card_per_heading() {
    let (live, cookie) = session();
    let html = record_page(&live, &cookie, SPEC);
    assert!(has_id(&html, "c-001") && has_id(&html, "s-001"));
}

/// C-3039: a record over 1 MiB renders a `hex-error` "record too large", still a 200 page.
#[test]
fn c3039_an_oversized_record_renders_an_error_block() {
    let (live, cookie) = session();
    let html = record_page(&live, &cookie, "hostile/big.md");
    assert!(html.contains("record too large"));
}

/// C-3039: an oversized plan is no plan, so no plan page is built from part of it.
#[test]
fn c3039_an_oversized_plan_builds_no_plan_page() {
    let repo = fixture_repo();
    let big = ".agents/plans/plan_big.md";
    let mut source = fs::read_to_string(repo.root().join(PLAN)).unwrap_or_else(|e| panic!("{e}"));
    source.push_str(&"x".repeat(1024 * 1024));
    fs::write(repo.root().join(big), source).unwrap_or_else(|e| panic!("{e}"));
    repo.commit_all("an oversized plan");
    let live = start(repo, &[]);
    let cookie = login(&live);
    assert!(record_page(&live, &cookie, big).contains("record too large"));
    let dag = request(
        live.server.port(),
        &format!("/r/{big}/dag"),
        &[("Cookie", cookie.as_str()), ("Accept", "text/html")],
    );
    assert_eq!(dag.status, 404, "{}", dag.text());
}

/// C-3084 through the view: a hostile record carries no inline script, handler or
/// `javascript:` link into the page.
#[test]
fn c3084_a_hostile_record_stays_inert_in_the_view() {
    let (live, cookie) = session();
    let html = record_page(&live, &cookie, "hostile/hostile.md");
    // Raw HTML is shown as escaped text in a code block, so the words stay; the tags and handlers do not.
    assert!(
        !html.contains("<script>alert") && !html.contains("<img src=\"x\""),
        "raw script and image tags are escaped or dropped"
    );
    assert!(!html.contains(" onerror=\""));
    assert!(!html.contains("href=\"javascript:"));
    assert!(!html.contains("href=\"http://"));
    assert!(!html.contains("<iframe"));
    assert!(
        !html.contains("src=\"https://example.com"),
        "remote images are links"
    );
}

// --- chrome pages ---------------------------------------------------------------------

/// S-001, S-004: the session home, inbox and activity pages render; an unknown inbox item is 404.
#[test]
fn c3061_chrome_pages_render() {
    let (live, cookie) = session();
    for target in ["/", "/inbox", "/activity"] {
        let html = page(&live, &cookie, target);
        assert!(
            hex_tags(&html).iter().any(|tag| tag.name == "hex-shell"),
            "{target}"
        );
    }
    let missing = request(
        live.server.port(),
        "/inbox/no-such-item",
        &[("Cookie", &cookie), ("Accept", "application/json")],
    );
    assert_eq!(missing.status, 404);
}

/// C-3061: `/gallery` (with `--gallery`) is `hex_ui::gallery_html(false)`, and
/// `/gallery?ws=1` is `hex_ui::gallery_html(true)`, the page with the socket.
#[test]
fn c3061_the_gallery_page_is_the_component_library() {
    let live = start(fixture_repo(), &["--gallery"]);
    let cookie = login(&live);
    for (path, ws) in [("/gallery", false), ("/gallery?ws=1", true)] {
        let html = page(&live, &cookie, path);
        let expected = hex_ui::gallery_html(ws).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(html, expected, "{path}");
    }
}

// --- C-3099 size and time ----------------------------------------------------------------

/// The reference plan: a real plan of at most 120 KB of Markdown, the absolute budget's fixture.
const REFERENCE: &str = ".agents/plans/plan_reference_real.md";

/// The bytes the server sends for a record page when the client offers `zstd`, the one encoding it sends,
/// and the zstd level-3 size of the record's Markdown source.
fn served_and_source_sizes(live: &Live, cookie: &str, record: &str) -> (usize, usize) {
    let resp = request(
        live.server.port(),
        &format!("/r/{record}"),
        &[
            ("Cookie", cookie),
            ("Accept", "text/html"),
            ("Accept-Encoding", "zstd"),
        ],
    );
    assert_eq!(resp.status, 200, "{record}");
    assert_eq!(resp.header("content-encoding"), Some("zstd"), "{record}");
    let source = fs::read(live.repo.root().join(record)).unwrap_or_else(|error| panic!("{error}"));
    let packed = zstd::encode_all(source.as_slice(), 3).unwrap_or_else(|error| panic!("{error}"));
    (resp.body.len(), packed.len())
}

/// C-3099, "Amendment 2026-12-05: page-weight budget on real plans": the reference plan's HTML is at most 100 KB as served.
#[test]
fn c3099_the_reference_plan_html_is_within_100_kb() {
    let (live, cookie) = session();
    let markdown = fs::metadata(live.repo.root().join(REFERENCE))
        .unwrap_or_else(|error| panic!("{error}"))
        .len();
    assert!(
        markdown <= 120 * 1024,
        "the reference plan is {markdown} bytes of Markdown, over 120 KB"
    );
    let (served, source) = served_and_source_sizes(&live, &cookie, REFERENCE);
    assert!(
        served <= 100 * 1024,
        "{served} bytes served, Markdown zstd-3 {source}"
    );
}

/// C-3099, "Amendment 2026-12-05: page-weight budget on real plans": a real plan's served HTML is at most 1.25 x the zstd level-3 size of its Markdown.
#[test]
fn c3099_plan_html_is_within_1_25_of_its_markdown_zstd_size() {
    let (live, cookie) = session();
    for record in [REFERENCE, LARGEST] {
        let (served, source) = served_and_source_sizes(&live, &cookie, record);
        let blocks = served_html(&live, &cookie, record)
            .matches("<hex-diagram")
            .count();
        // C-3099c (meta ruling 2026-12-06): 1.25 x source + 2,048 B per served diagram block.
        assert!(
            served * 4 <= source * 5 + blocks * 2048 * 4,
            "{record}: {served} bytes served, Markdown zstd-3 {source}, {blocks} diagram blocks"
        );
    }
}

/// The decoded HTML of a record page, as served with `Accept-Encoding: zstd`.
fn served_html(live: &Live, cookie: &str, record: &str) -> String {
    let resp = request(
        live.server.port(),
        &format!("/r/{record}"),
        &[
            ("Cookie", cookie),
            ("Accept", "text/html"),
            ("Accept-Encoding", "zstd"),
        ],
    );
    let html = zstd::decode_all(resp.body.as_slice()).unwrap_or_else(|error| panic!("{error}"));
    String::from_utf8(html).unwrap_or_else(|error| panic!("{error}"))
}

/// C-3099c: a diagram block's compressed cost in the reference page stays within its 2,048 B allowance.
#[test]
fn c3099_a_diagram_block_costs_at_most_2048_bytes_compressed() {
    let (live, cookie) = session();
    let html = served_html(&live, &cookie, REFERENCE);
    let (mut stripped, mut rest) = (String::new(), html.as_str());
    while let Some((head, tail)) = rest.split_once("<hex-diagram") {
        stripped.push_str(head);
        rest = tail.split_once("</hex-diagram>").expect("a closed block").1;
    }
    stripped.push_str(rest);
    let blocks = html.matches("<hex-diagram").count();
    let zstd3 = |text: &str| zstd::encode_all(text.as_bytes(), 3).map_or(0, |bytes| bytes.len());
    let cost = zstd3(&html).saturating_sub(zstd3(&stripped));
    assert!(blocks > 0, "the reference plan serves no diagram block");
    assert!(
        cost <= blocks * 2048,
        "{blocks} blocks cost {cost} B compressed, allowance {} B",
        blocks * 2048
    );
}

/// The record's NFR: the render p95 of the size fixture is at most 50 ms
/// (a warm server; the first request is discarded).
#[test]
fn nfr_the_largest_plan_renders_with_a_p95_of_50_ms() {
    let (live, cookie) = session();
    let target = format!("/r/{LARGEST}");
    let _ = page(&live, &cookie, &target);
    let mut times = Vec::new();
    for _ in 0..40 {
        let begun = Instant::now();
        let _ = page(&live, &cookie, &target);
        times.push(begun.elapsed());
    }
    times.sort();
    let p95 = times[times.len() - 3];
    // The 50 ms is a release-build target: comrak's parse alone is ~100 ms unoptimised.
    let limit = if cfg!(debug_assertions) { 2_000 } else { 50 };
    assert!(p95 <= Duration::from_millis(limit), "p95 {p95:?}");
}

// --- C-3033 record.changed --------------------------------------------------------------

/// C-3033, C-3097: an edit of one paragraph reaches a subscribed socket as
/// `record.changed` holding that block only, with every block key in `order`.
#[test]
fn c3033_record_changed_carries_the_changed_blocks_only() {
    let (live, cookie) = session();
    let mut ws = ws_connect(&live, &cookie);
    ws_hello(&mut ws, &[json!({"topic": "record", "key": PLAN})]);
    let snapshot = ws_until(&mut ws, "snapshot");
    assert_eq!(snapshot["data"]["topic"], "record");
    let path = live.repo.root().join(PLAN);
    let text = fs::read_to_string(&path).unwrap_or_default();
    let edited = text.replace(
        "Every subscriber sees every change.",
        "Every subscriber sees each change at once.",
    );
    assert_ne!(text, edited);
    fs::write(&path, &edited).unwrap_or_else(|error| panic!("{error}"));
    let event = ws_until(&mut ws, "record.changed");
    let data = &event["data"];
    assert_eq!(data["path"], PLAN);
    let rev = hex_of(&Sha256::digest(edited.as_bytes()));
    assert_eq!(data["rev"], rev);
    let order = data["order"].as_array().unwrap_or_else(|| panic!("{data}"));
    let blocks = data["blocks"]
        .as_array()
        .unwrap_or_else(|| panic!("{data}"));
    assert_eq!(blocks.len(), 1, "one paragraph changed: {data}");
    assert!(blocks.len() < order.len());
    assert!(order.contains(&blocks[0]["key"]));
    assert!(
        blocks[0]["html"]
            .as_str()
            .is_some_and(|html| html.contains("each change at once"))
    );
}

// --- carried items 2, 3, 4, 7 --------------------------------------------------------------

/// Item 7, C-3012: each pipeline row carries `id="pipe-<id lower>"` and a label the palette lists.
#[test]
fn item7_pipeline_rows_carry_ids_and_labels() {
    let (live, cookie) = session();
    let html = record_page(&live, &cookie, PLAN);
    let rows = attr_values(&html, "id")
        .into_iter()
        .filter(|id| id.starts_with("pipe-"))
        .collect::<Vec<_>>();
    assert_eq!(rows.iter().collect::<BTreeSet<_>>().len(), 3, "{rows:?}");
    let at = html.find("id=\"pipe-p1\"").unwrap_or_default();
    let row = html.get(at..at.saturating_add(800)).unwrap_or_default();
    assert!(row.contains("render"), "the row carries a label: {row}");
}

/// Item 2, C-3015: the needs-you readout counts the session's open and proceeded
/// decisions: none in the fixtures, so the header says so, and the page follows the `inbox` topic.
#[test]
fn item2_the_needs_you_readout_is_server_rendered_and_session_wide() {
    let (live, cookie) = session();
    let html = record_page(&live, &cookie, PLAN);
    let at = html
        .find("data-readout=\"needs-you\"")
        .unwrap_or_else(|| panic!("no needs-you readout"));
    let cell = html.get(at..at.saturating_add(300)).unwrap_or_default();
    assert!(
        cell.contains('0') || cell.contains("none") || cell.contains("nothing"),
        "no decision is open: {cell}"
    );
    assert!(!cell.contains("blocked"));
    let status_bar = page(&live, &cookie, "/");
    assert!(
        status_bar.contains("data-needs>Nothing needs you<"),
        "the status bar says nothing needs you"
    );
}

/// Item 3, C-3050: inbox rows and their `<template>` fill only C-3050 fields; there is no `title`.
#[test]
fn item3_inbox_rows_use_c3050_fields_only() {
    let (live, cookie) = session();
    let mut ws = ws_connect(&live, &cookie);
    ws_hello(&mut ws, &[json!({"topic": "inbox"})]);
    ws_until(&mut ws, "snapshot");
    ws_send(
        &mut ws,
        &json!({
            "schema_version": 1,
            "id": ulid(2),
            "type": "press",
            "data": {"path": "hostile/hostile.md", "control": "approve"}
        }),
    );
    let ack = ws_until(&mut ws, "ack");
    assert_eq!(ack["ok"], true, "{ack}");
    let html = page(&live, &cookie, "/inbox");
    let allowed: BTreeSet<&str> = [
        "kind",
        "record",
        "anchor_id",
        "control",
        "decision",
        "class",
        "proposal",
        "state",
        "created",
        "values",
        "excerpt",
    ]
    .into_iter()
    .collect();
    // Rows and the template only: a detail carries its own fields (`body`, `answer`).
    let rows: String = html
        .match_indices("<li id=\"inbox-row-")
        .filter_map(|(at, _)| html.get(at..)?.split("</li>").next())
        .chain(
            html.split("<template")
                .skip(1)
                .filter_map(|rest| rest.split("</template>").next()),
        )
        .collect();
    let fields = attr_values(&rows, "data-field");
    assert!(
        !fields.is_empty(),
        "the row and the template carry data-field"
    );
    for field in &fields {
        assert!(
            allowed.contains(field.as_str()),
            "data-field {field:?} is not a C-3050 field"
        );
    }
    for needed in ["kind", "record", "state", "created"] {
        assert!(fields.iter().any(|field| field == needed), "{needed}");
    }
    assert!(!fields.iter().any(|field| field == "title"));
    assert!(html.contains("<template"), "the row template");
}

fn write_event(
    repo: &TempRepo,
    record: &str,
    id: &str,
    thread: &str,
    kind: &str,
    author: &str,
    anchor: bool,
) {
    let digest = Sha256::digest(record.as_bytes());
    let key = hex_of(digest.get(..8).unwrap_or_default());
    let bytes = fs::read(repo.root().join(record)).unwrap_or_default();
    let rev = hex_of(&Sha256::digest(&bytes));
    let anchor = if anchor {
        json!({
            "rev": rev, "proj_version": 1, "block": "none",
            "quote": {"exact": "generic", "prefix": "", "suffix": ""},
            "pos": {"start": 2, "end": 9}
        })
    } else {
        Value::Null
    };
    let event = json!({
        "schema_version": 1, "id": id, "thread": thread, "kind": kind, "record": record,
        "anchor": anchor, "body": format!("a {kind} by {author}"), "author": author,
        "credential": if author == "agent" { "agent" } else { "link" },
        "worktree": repo.root().display().to_string(), "branch": "main",
        "created": "2026-12-05T10:00:00Z"
    });
    repo.write(
        &format!(".git/hex/console/comments/{key}/{id}.json"),
        &event.to_string(),
    );
}

/// Item 4, C-3021: a thread's state word is derived from the fold and the last message's author:
/// open and last by the agent is "your turn", open and last by a human is "agent reading".
#[test]
fn item4_thread_words_follow_the_last_author() {
    let repo = fixture_repo();
    let root_a = format!("c{}", ulid(10));
    let root_b = format!("c{}", ulid(20));
    let thread_a = format!("t{}", ulid(10));
    let thread_b = format!("t{}", ulid(20));
    write_event(&repo, GENERIC, &root_a, &thread_a, "comment", "human", true);
    write_event(
        &repo,
        GENERIC,
        &format!("c{}", ulid(11)),
        &thread_a,
        "reply",
        "agent",
        false,
    );
    write_event(&repo, GOAL, &root_b, &thread_b, "comment", "human", true);
    let live = start(repo, &[]);
    let cookie = login(&live);
    let generic = page(&live, &cookie, &format!("/r/{GENERIC}/threads"));
    assert!(generic.contains("your turn"), "{generic}");
    assert!(generic.contains("data-author=\"agent\""));
    let goal = page(&live, &cookie, &format!("/r/{GOAL}/threads"));
    assert!(goal.contains("agent reading"), "{goal}");
    assert!(
        !generic.contains("draft") && !goal.contains("draft"),
        "draft is not a thread state"
    );
}
