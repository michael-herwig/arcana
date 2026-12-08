//! The overview's routes: the gate host's list, `/open`, the sessions API,
//! `enter` and the stream, and the session host's one route, where a ticket
//! becomes the host's own cookie. The origin layer wraps these routes in the
//! daemon, so a request arrives already admitted.

use std::fmt::Write as _;
use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::ws::{WebSocketUpgrade, rejection::WebSocketUpgradeRejection};
use axum::extract::{DefaultBodyLimit, Path, RawQuery, State};
use axum::http::header::{CONTENT_TYPE, HOST, LOCATION, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::{Map, Value, json};

use super::Overview;
use super::listing::{self, Entry};
use super::store::{self, GRANT_MAX_AGE};
use super::stream;
use crate::gate_daemon::origin::GATE_HOST;
use crate::gate_daemon::pair::with_cookie;
use crate::gate_daemon::state::HostKind;

const MAX_BODY: usize = 16 * 1024;
const LONGEST_NEXT: usize = 512;
const COOKIE: &str = "hex_gs";

pub(super) fn gate(overview: Arc<Overview>) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/open/{sid}", get(open))
        .route("/api/v1/sessions", get(sessions))
        .route("/api/v1/enter", post(enter))
        .route("/ws/v1", get(socket))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .with_state(overview)
}

pub(super) fn session(overview: Arc<Overview>) -> Router {
    Router::new()
        .route("/_gate/enter", get(redeem))
        .with_state(overview)
}

// ----------------------------------------------------------- answers

fn refuse(status: StatusCode, class: &str, message: &str, hint: Option<&str>) -> Response {
    let mut error = Map::new();
    error.insert("class".to_owned(), json!(class));
    error.insert("retryable".to_owned(), json!(false));
    error.insert("message".to_owned(), json!(message));
    if let Some(hint) = hint {
        error.insert("hint".to_owned(), json!(hint));
    }
    (status, axum::Json(json!({ "error": error }))).into_response()
}

fn unauthorized(message: &str) -> Response {
    refuse(StatusCode::UNAUTHORIZED, "unauthorized", message, None)
}

fn invalid(message: &str) -> Response {
    refuse(StatusCode::BAD_REQUEST, "invalid_input", message, None)
}

fn internal(message: &str) -> Response {
    refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal", message, None)
}

fn html(status: StatusCode, body: String) -> Response {
    (status, [(CONTENT_TYPE, "text/html; charset=utf-8")], body).into_response()
}

/// The page, with `metas` in its head and `body` at the end of its main.
fn page(metas: &[(&str, &str)], body: &str) -> Response {
    let Ok(built) = hex_ui::gate::overview_page() else {
        return internal("the page is not available");
    };
    let mut tags = String::new();
    for (name, content) in metas {
        let _ = write!(
            tags,
            "<meta name=\"{name}\" content=\"{}\">",
            listing::escape(content)
        );
    }
    let built = built
        .replacen("</head>", &format!("{tags}</head>"), 1)
        .replacen("</main>", &format!("{body}</main>"), 1);
    html(StatusCode::OK, built)
}

/// What an unpaired browser meets on a page: the pairing page's button.
fn unpaired_page() -> Response {
    match hex_ui::gate::unauthorised_page() {
        Ok(body) => html(StatusCode::UNAUTHORIZED, body),
        Err(_) => unauthorized("this browser is not paired"),
    }
}

/// `page` with the gate cookie re-issued, so every use renews its 30 days.
fn renewed(overview: &Overview, headers: &HeaderMap, page: Response) -> Response {
    match overview.browsers.cookie(headers) {
        Some(cookie) => with_cookie(page, &cookie),
        None => page,
    }
}

// ------------------------------------------------------------- hosts

/// The gate hosts: the one that has session origins and the ones that do not.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// `hex-gate.localhost`: sessions open on their own origins.
    Gate,
    /// `localhost` or an `allowed_host`: no session origins exist there.
    Direct,
}

fn place(overview: &Overview, headers: &HeaderMap) -> Result<Place, Response> {
    let kind = headers
        .get(HOST)
        .and_then(|host| host.to_str().ok())
        .map_or(HostKind::Unknown, |host| {
            overview.state.hosts.classify(host)
        });
    match kind {
        HostKind::Gate => Ok(Place::Gate),
        HostKind::Localhost | HostKind::Allowed => Ok(Place::Direct),
        HostKind::Session(_) | HostKind::Unknown => Err(refuse(
            StatusCode::FORBIDDEN,
            "policy",
            "this host is not an origin of the gate",
            None,
        )),
    }
}

fn only_gate(place: Place) -> Result<(), Response> {
    match place {
        Place::Gate => Ok(()),
        Place::Direct => Err(refuse(
            StatusCode::CONFLICT,
            "conflict",
            "this host has no session origins",
            Some("open hex-gate.localhost, or use the session's own address"),
        )),
    }
}

// ------------------------------------------------------------- the list

async fn index(State(overview): State<Arc<Overview>>, headers: HeaderMap) -> Response {
    let place = match place(&overview, &headers) {
        Ok(place) => place,
        Err(refusal) => return refusal,
    };
    if overview.browsers.authenticate(&headers).is_none() {
        return unpaired_page();
    }
    let sessions = listing::sessions(&overview.sessions);
    let port_of = |id: &str| overview.state.registry.session(id).map(|found| found.port);
    let entry = match place {
        Place::Gate => Entry::Open,
        Place::Direct => Entry::Direct { port_of: &port_of },
    };
    let list = page(&[("hex-mode", "list")], &listing::markup(&sessions, &entry));
    renewed(&overview, &headers, list)
}

async fn sessions(State(overview): State<Arc<Overview>>, headers: HeaderMap) -> Response {
    if let Err(refusal) = place(&overview, &headers) {
        return refusal;
    }
    if overview.browsers.authenticate(&headers).is_none() {
        return unauthorized("this browser is not paired");
    }
    axum::Json(listing::body(&listing::sessions(&overview.sessions))).into_response()
}

// ------------------------------------------------------------- open

async fn open(
    State(overview): State<Arc<Overview>>,
    Path(server_id): Path<String>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Response {
    let place = match place(&overview, &headers) {
        Ok(place) => place,
        Err(refusal) => return refusal,
    };
    if overview.browsers.authenticate(&headers).is_none() {
        return unpaired_page();
    }
    if let Err(refusal) = only_gate(place) {
        return refusal;
    }
    if overview.sessions.state_of(&server_id).is_none() {
        return refuse(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such session",
            Some("the session may have ended"),
        );
    }
    let path = param(query.as_deref(), "path").unwrap_or_else(|| "/".to_owned());
    if !allowed_next(&path) {
        return invalid("the path is not one a session serves");
    }
    let opening = page(
        &[
            ("hex-mode", "open"),
            ("hex-server", &server_id),
            ("hex-path", &path),
        ],
        "",
    );
    renewed(&overview, &headers, opening)
}

// ------------------------------------------------------------- enter

/// The JSON object a request carries; a duplicate key is refused.
fn object(body: &[u8]) -> Result<Map<String, Value>, Response> {
    match crate::gate::proto::from_slice::<Value>(body) {
        Ok(Value::Object(object)) => Ok(object),
        _ => Err(invalid("the body must be one JSON object")),
    }
}

async fn enter(State(overview): State<Arc<Overview>>, headers: HeaderMap, body: Bytes) -> Response {
    let place = match place(&overview, &headers) {
        Ok(place) => place,
        Err(refusal) => return refusal,
    };
    let Some(pairing) = overview.browsers.authenticate(&headers) else {
        return unauthorized("this browser is not paired");
    };
    if let Err(refusal) = only_gate(place) {
        return refusal;
    }
    let fields = match object(&body) {
        Ok(fields) => fields,
        Err(refusal) => return refusal,
    };
    let text = |name: &str| fields.get(name).and_then(Value::as_str);
    let (Some(server_id), Some(nonce), Some(signature)) =
        (text("server_id"), text("nonce"), text("signature"))
    else {
        return invalid("the body needs server_id, nonce and signature");
    };
    let path = text("path").unwrap_or("/");
    if overview.sessions.state_of(server_id).is_none() {
        return refuse(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such session",
            Some("the session may have ended"),
        );
    }
    if !allowed_next(path) {
        return invalid("the path is not one a session serves");
    }
    if overview
        .browsers
        .verify_proof(&pairing, "enter", server_id, nonce, signature)
        .is_err()
    {
        return unauthorized("the proof does not verify");
    }
    let Some(ticket) = store::secret() else {
        return internal("no random bytes");
    };
    let label = server_id.to_ascii_lowercase();
    overview
        .store()
        .put_ticket(&ticket, &label, &pairing, overview.clock.now());
    let url = format!(
        "http://s-{label}.{GATE_HOST}:{}/_gate/enter?t={ticket}&next={}",
        overview.state.config.port(),
        encode(path),
    );
    axum::Json(json!({ "url": url })).into_response()
}

// ------------------------------------------------------- the session host

async fn redeem(
    State(overview): State<Arc<Overview>>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Response {
    let Some(HostKind::Session(label)) = headers
        .get(HOST)
        .and_then(|host| host.to_str().ok())
        .map(|host| overview.state.hosts.classify(host))
    else {
        return refuse(
            StatusCode::FORBIDDEN,
            "policy",
            "this host is not a session origin",
            None,
        );
    };
    let now = overview.clock.now();
    let spent = param(query.as_deref(), "t")
        .and_then(|ticket| overview.store().take_ticket(&ticket, &label, now));
    let Some(pairing) = spent else {
        return unauthorized("the ticket is not good");
    };
    let next = param(query.as_deref(), "next").unwrap_or_else(|| "/".to_owned());
    if !allowed_next(&next) {
        return invalid("the path is not one a session serves");
    }
    let Some(value) = store::secret() else {
        return internal("no random bytes");
    };
    overview.store().put_grant(&value, &label, &pairing, now);
    let cookie =
        format!("{COOKIE}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={GRANT_MAX_AGE}");
    let (Ok(location), Ok(cookie)) = (HeaderValue::from_str(&next), HeaderValue::from_str(&cookie))
    else {
        return internal("the redirect could not be built");
    };
    (
        StatusCode::SEE_OTHER,
        [(LOCATION, location), (SET_COOKIE, cookie)],
    )
        .into_response()
}

// ----------------------------------------------------------- the stream

async fn socket(
    State(overview): State<Arc<Overview>>,
    headers: HeaderMap,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    if let Err(refusal) = place(&overview, &headers) {
        return refusal;
    }
    let Some(pairing) = overview.browsers.authenticate(&headers) else {
        return unauthorized("this browser is not paired");
    };
    let upgrade = match upgrade {
        Ok(upgrade) => upgrade,
        Err(rejection) => return rejection.into_response(),
    };
    overview.changed();
    let subscription = overview.hub.subscribe(&pairing);
    let hub = Arc::clone(&overview.hub);
    upgrade
        .max_message_size(MAX_BODY)
        .on_upgrade(move |socket| stream::run(hub, subscription, socket))
}

// ------------------------------------------------------------- paths

/// The value of `name` in a query, decoded.
fn param(query: Option<&str>, name: &str) -> Option<String> {
    query?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (decode(key) == name).then(|| decode(value))
    })
}

fn decode(text: &str) -> String {
    let mut bytes = text.bytes();
    let mut out = Vec::new();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let digit = |byte: Option<u8>| byte.and_then(|b| char::from(b).to_digit(16));
            match (digit(bytes.next()), digit(bytes.next())) {
                (Some(high), Some(low)) => out.push(u8::try_from(high * 16 + low).unwrap_or(b'?')),
                _ => out.push(b'?'),
            }
        } else {
            out.push(byte);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `text` with every byte outside the unreserved set percent-encoded.
fn encode(text: &str) -> String {
    text.bytes().fold(String::new(), |mut out, byte| {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
        out
    })
}

/// True when `next` is a path a session origin serves: the relay's allowlist,
/// after the path rules that refuse encoded separators, `..`, empty segments,
/// a backslash, a colon and a short-name `~` digit. An optional query is plain
/// name-value text.
pub(super) fn allowed_next(next: &str) -> bool {
    if next.len() > LONGEST_NEXT || !next.starts_with('/') {
        return false;
    }
    let (path, query) = match next.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (next, None),
    };
    if query.is_some_and(|query| {
        !query
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-._~=&%".contains(&byte))
    }) {
        return false;
    }
    if path == "/" {
        return true;
    }
    let segments: Vec<&str> = path.split('/').skip(1).collect();
    let clean = segments.iter().all(|segment| {
        !segment.is_empty()
            && *segment != "."
            && *segment != ".."
            && segment
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte))
    }) && !path
        .as_bytes()
        .windows(2)
        .any(|pair| matches!(pair, [b'~', digit] if digit.is_ascii_digit()));
    clean
        && matches!(
            segments.as_slice(),
            ["r" | "t" | "f" | "assets", _, ..] | ["inbox", ..] | ["activity"] | ["ws", "v1"]
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_allowlist_admits_what_a_session_serves() {
        for next in [
            "/",
            "/inbox",
            "/inbox/a",
            "/activity",
            "/r/a",
            "/t/a",
            "/f/a/b",
            "/assets/x.js",
            "/ws/v1",
            "/inbox?x=1&y=%20",
        ] {
            assert!(allowed_next(next), "{next}");
        }
    }

    #[test]
    fn the_allowlist_refuses_the_rest() {
        for next in [
            "",
            "inbox",
            "//x",
            "/r",
            "/r/",
            "/r//x",
            "/r/../x",
            "/r/a%2Fb",
            "/r/a\\b",
            "/r/a:b",
            "/r/PROGRA~1",
            "/activity/x",
            "/ws",
            "/gate/v1/summary",
            "/inbox?a b",
            "/inbox/\u{0}",
        ] {
            assert!(!allowed_next(next), "{next:?}");
        }
    }

    #[test]
    fn a_path_survives_the_ticket_url() {
        assert_eq!(decode(&encode("/inbox?a=1")), "/inbox?a=1");
        assert_eq!(encode("/inbox"), "%2Finbox");
    }
}
