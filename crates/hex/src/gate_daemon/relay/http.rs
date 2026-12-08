//! The HTTP relay: who may read, which request headers reach the session,
//! which answer headers and content types come back, and the failures of
//! a session that cannot answer.

use std::sync::Arc;

use crate::gate::proto::SessionState;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::{
    ACCEPT, ACCEPT_LANGUAGE, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_SECURITY_POLICY,
    CONTENT_TYPE, COOKIE, ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED, LOCATION, VARY,
};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::json;

use super::path::{self, Route};
use super::{Grant, Relay, socket};
use crate::gate_daemon::control::{ClientError, SessionClient, SessionResponse};
use crate::gate_daemon::origin::GATE_HOST;
use crate::gate_daemon::router::SessionHost;

/// The cookie that grants a browser the reads of one session.
const GRANT_COOKIE: &str = "hex_gs";

/// What a client is told to wait before it retries a session that failed.
const RETRY_UNAVAILABLE: u64 = 5;

/// What a client is told to wait while the daemon drains.
const RETRY_DRAINING: u64 = 2;

/// The content types the relay passes, by media type.
const CONTENT_TYPES: [&str; 10] = [
    "text/html",
    "text/css",
    "text/javascript",
    "application/json",
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/svg+xml",
    "font/woff2",
];

/// A request that passed the credential and found a session to relay to.
pub(super) struct Admitted {
    pub(super) label: String,
    pub(super) cookie: String,
    pub(super) grant: Grant,
    pub(super) client: SessionClient,
}

pub(super) async fn handle(State(relay): State<Arc<Relay>>, request: Request) -> Response {
    let Some(SessionHost(label)) = request.extensions().get::<SessionHost>().cloned() else {
        return not_found("no session answers on this host");
    };
    let label = canonical(&label);
    if relay.is_draining() {
        return draining();
    }
    let Some(route) = path::classify(request.uri().path()) else {
        return not_found("no such page");
    };
    let reads = matches!(*request.method(), Method::GET | Method::HEAD);
    if route == Route::Page && !reads {
        return fail(
            StatusCode::METHOD_NOT_ALLOWED,
            "invalid_input",
            None,
            "only reads are relayed",
        );
    }
    let admitted = match admit(&relay, &label, &request) {
        Ok(admitted) => admitted,
        Err(refusal) => return refusal,
    };
    match route {
        Route::Page => {
            let (target, headers) = forwarded(&request);
            drop(request);
            page(&relay, &target, &headers, &admitted).await
        }
        Route::Socket => socket::upgrade(relay, admitted, request).await,
    }
}

/// The table's key for a host label: a browser sends the label lower-cased, the
/// table holds the upper-case ULID. A label that is no ULID stays as it is, so
/// it never matches a ULID key (a lookup that misses is the 404).
fn canonical(label: &str) -> String {
    let upper = label.to_ascii_uppercase();
    if crate::ulid::parse_at(&upper, u64::MAX).is_ok() {
        upper
    } else {
        label.to_owned()
    }
}

fn draining() -> Response {
    fail(
        StatusCode::SERVICE_UNAVAILABLE,
        "unavailable",
        Some(RETRY_DRAINING),
        "the gate is shutting down",
    )
}

fn admit(relay: &Relay, label: &str, request: &Request) -> Result<Admitted, Response> {
    let cookie = grant_cookie(request.headers());
    let grant = cookie
        .as_deref()
        .and_then(|value| relay.grants.grant(label, value));
    let (Some(cookie), Some(grant)) = (cookie, grant) else {
        return Err(unauthorized(relay, request.headers()));
    };
    match relay.sessions.state_of(label) {
        None => return Err(not_found("no such session")),
        Some(SessionState::Incompatible) => {
            return Err(fail(
                StatusCode::CONFLICT,
                "conflict",
                None,
                "the session speaks another gate interface version",
            ));
        }
        Some(_) => {}
    }
    let Some(client) = relay.sessions.client(label) else {
        return Err(not_found("no such session"));
    };
    Ok(Admitted {
        label: label.to_owned(),
        cookie,
        grant,
        client,
    })
}

/// The value of the `hex_gs` cookie, if the request carries one.
fn grant_cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(name, value)| (name == GRANT_COOKIE).then(|| value.to_owned()))
}

/// The session's path of a request and the only headers that travel with it.
fn forwarded(request: &Request) -> (String, HeaderMap) {
    let at = request.uri().path();
    let target = match request.uri().query() {
        Some(query) => format!("/c{at}?{query}"),
        None => format!("/c{at}"),
    };
    let mut headers = HeaderMap::new();
    for name in [ACCEPT, ACCEPT_LANGUAGE, IF_NONE_MATCH, IF_MODIFIED_SINCE] {
        for value in request.headers().get_all(&name) {
            headers.append(name.clone(), value.clone());
        }
    }
    (target, headers)
}

async fn page(relay: &Relay, target: &str, headers: &HeaderMap, admitted: &Admitted) -> Response {
    match admitted
        .client
        .get_raw(target, headers, relay.settings.timeout)
        .await
    {
        Ok(answer) => relayed(answer, admitted.client.port()),
        Err(error) => upstream_failure(error),
    }
}

/// The browser's answer for what the session said: its status and body with
/// the few headers that may pass, or a 502 when the answer is not one the
/// relay may pass on.
fn relayed(answer: SessionResponse, port: u16) -> Response {
    let SessionResponse {
        status,
        headers,
        body,
    } = answer;
    let Ok(status) = StatusCode::from_u16(status) else {
        return bad_answer("the session answered a status the gate cannot relay");
    };
    let mut types = headers.get_all(CONTENT_TYPE).iter();
    let (content_type, extra) = (types.next(), types.next());
    let essence = content_type
        .and_then(|value| value.to_str().ok())
        .map(|value| {
            value
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase()
        });
    let bodyless = status == StatusCode::NO_CONTENT
        || status == StatusCode::NOT_MODIFIED
        || (status.is_redirection() && body.is_empty());
    let listed = essence
        .as_deref()
        .is_some_and(|essence| CONTENT_TYPES.contains(&essence));
    if extra.is_some() || !(listed || (bodyless && content_type.is_none())) {
        return bad_answer("the session answered a content type the gate does not relay");
    }
    let location = match headers.get(LOCATION) {
        None => None,
        Some(value) => match local_path(value, port) {
            Some(path) => Some(path),
            None => return bad_answer("the session redirected outside its own pages"),
        },
    };

    let mut response = Response::new(Body::empty());
    *response.status_mut() = status;
    let out = response.headers_mut();
    out.insert(CONTENT_LENGTH, HeaderValue::from(body.len()));
    for name in [CONTENT_TYPE, ETAG, LAST_MODIFIED, CONTENT_ENCODING, VARY] {
        for value in headers.get_all(&name) {
            out.append(name.clone(), value.clone());
        }
    }
    if let Some(location) = location {
        out.insert(LOCATION, location);
    }
    let sandbox = headers
        .get(CONTENT_SECURITY_POLICY)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("sandbox"));
    if sandbox && essence.as_deref() != Some("text/html") {
        out.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static("sandbox"));
    }
    *response.body_mut() = Body::from(body);
    response
}

/// A `Location` the browser may follow: a path, or an absolute URL of the
/// session's own loopback listener cut to its path.
fn local_path(value: &HeaderValue, port: u16) -> Option<HeaderValue> {
    let text = value.to_str().ok()?;
    let own = format!("http://127.0.0.1:{port}");
    let path = match text.strip_prefix(own.as_str()) {
        Some("") => "/".to_owned(),
        Some(rest) if rest.starts_with('/') => rest.to_owned(),
        Some(rest) if rest.starts_with('?') => format!("/{rest}"),
        Some(_) => return None,
        None => text.to_owned(),
    };
    let plain = path.starts_with('/')
        && !path.starts_with("//")
        && path
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && byte != b'\\');
    if plain {
        HeaderValue::from_str(&path).ok()
    } else {
        None
    }
}

pub(super) fn upstream_failure(error: ClientError) -> Response {
    match error {
        ClientError::Timeout => fail(
            StatusCode::GATEWAY_TIMEOUT,
            "timeout",
            None,
            "the session did not answer in time",
        ),
        ClientError::BadPath => not_found("no such page"),
        _ => fail(
            StatusCode::BAD_GATEWAY,
            "unavailable",
            Some(RETRY_UNAVAILABLE),
            "the session server is unreachable",
        ),
    }
}

fn bad_answer(message: &str) -> Response {
    fail(
        StatusCode::BAD_GATEWAY,
        "unavailable",
        Some(RETRY_UNAVAILABLE),
        message,
    )
}

pub(super) fn not_found(message: &str) -> Response {
    fail(StatusCode::NOT_FOUND, "not_found", None, message)
}

/// A refusal in the console's `error` object.
pub(super) fn fail(
    status: StatusCode,
    class: &str,
    retry_after: Option<u64>,
    message: &str,
) -> Response {
    let mut error = json!({
        "class": class,
        "retryable": status.is_server_error(),
        "message": message,
    });
    if let (Some(seconds), Some(fields)) = (retry_after, error.as_object_mut()) {
        fields.insert("retry_after_seconds".to_owned(), json!(seconds));
    }
    (status, axum::Json(json!({"error": error}))).into_response()
}

/// A browser without a live `hex_gs`: a page that goes back to the overview
/// when it asked for a page, the error object otherwise.
fn unauthorized(relay: &Relay, headers: &HeaderMap) -> Response {
    let wants_page = headers
        .get_all(ACCEPT)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .any(|value| value.to_ascii_lowercase().contains("text/html"));
    if !wants_page {
        return fail(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            None,
            "this session link is missing or has expired",
        );
    }
    let overview = format!("http://{GATE_HOST}:{}/", relay.state.config.port());
    let page = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"refresh\" content=\"0; url={overview}\">\
         <title>Session link expired</title></head><body>\
         <p>This session link has expired. <a href=\"{overview}\">Return to the overview</a>.</p>\
         </body></html>"
    );
    (
        StatusCode::UNAUTHORIZED,
        [(CONTENT_TYPE, "text/html; charset=utf-8")],
        page,
    )
        .into_response()
}
