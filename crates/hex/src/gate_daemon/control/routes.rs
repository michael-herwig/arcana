//! The control listener's routes: `hello`, the registration verbs and
//! `status`. Every route sits behind the same three checks.

use std::sync::Arc;

use crate::gate::envelope::TYPE_HELLO;
use crate::gate::proto::{
    self, GateState as Lifecycle, HelloBody, KeyState, RegisterRequest, ServerRef, StatusObject,
    StatusPairing,
};
use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Query, Request, State};
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST, ORIGIN};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::json;
use tokio::time::{Duration, Instant, sleep};

use super::admin::{KeyError, TrustStatus};
use super::client::ClientError;
use super::table::Admit;
use super::{Control, token_matches};
use crate::gate_daemon::pair::{ManualError, Offer, PairError, Pairing, PairingInfo, Trigger};
use crate::gate_daemon::state::HostMode;

const HELLO: &str = "/control/v1/hello";
const REGISTER: &str = "/control/v1/register";

/// The control protocol range this daemon speaks.
const PROTOCOL: [u32; 2] = [1, 1];

/// The largest request body a control route reads.
const MAX_BODY: usize = 64 * 1024;

/// The lowest port a session server may register.
const MIN_PORT: u16 = 1024;

/// How often `pair/pending` looks for a browser while it holds the request.
const PENDING_POLL: Duration = Duration::from_millis(100);

/// The longest user agent `pair/pending` hands to the terminal.
const PENDING_UA: usize = 60;

/// The longest code or pairing id a request may name.
const MAX_NAME: usize = 64;

pub(super) fn build(control: &Control) -> Router {
    Router::new()
        .route(HELLO, get(hello))
        .route(REGISTER, post(register))
        .route("/control/v1/heartbeat", post(heartbeat))
        .route("/control/v1/unregister", post(unregister))
        .route("/control/v1/status", get(status))
        .route("/control/v1/drain", post(drain))
        .route("/control/v1/pair", post(pair))
        .route("/control/v1/pair/pending", get(pending))
        .route("/control/v1/pair/confirm", post(confirm))
        .route("/control/v1/unpair", post(unpair))
        .route("/control/v1/key/reset", post(key_reset))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(control.clone(), guard))
        .with_state(control.clone())
}

fn refuse(status: StatusCode, slug: &str) -> Response {
    (status, axum::Json(json!({ "error": slug }))).into_response()
}

/// Origin and `Host` first, the token second: a page that rebinds a name to
/// this port learns nothing about the credential, and a request that carries
/// `Origin` never gets as far as a token check.
async fn guard(State(control): State<Control>, request: Request, next: Next) -> Response {
    let headers = request.headers();
    if headers.contains_key(ORIGIN) || !control.host_matches(headers) {
        return refuse(StatusCode::FORBIDDEN, "forbidden");
    }
    if request.uri().path() != HELLO && !control.bearer_matches(headers) {
        return refuse(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    next.run(request).await
}

impl Control {
    /// True for exactly one `Host` header naming `127.0.0.1:<control port>`.
    fn host_matches(&self, headers: &HeaderMap) -> bool {
        let want = format!("127.0.0.1:{}", self.port);
        let mut hosts = headers.get_all(HOST).iter();
        matches!((hosts.next(), hosts.next()), (Some(host), None) if host.as_bytes() == want.as_bytes())
    }

    fn bearer_matches(&self, headers: &HeaderMap) -> bool {
        let mut given = headers.get_all(AUTHORIZATION).iter();
        let (Some(value), None) = (given.next(), given.next()) else {
            return false;
        };
        value
            .to_str()
            .ok()
            .and_then(|text| text.strip_prefix("Bearer "))
            .is_some_and(|token| token_matches(&self.token, token))
    }

    /// `http://<host>:<port>`, the origin of the gate pages.
    fn origin(&self) -> String {
        let config = &self.state.config;
        let host = match config.host_mode() {
            HostMode::Auto => "hex-gate.localhost",
            HostMode::Localhost => "localhost",
        };
        format!("http://{host}:{}", config.port())
    }

    /// The audit append syncs to disk, so it runs on the blocking pool.
    async fn refuse_conflict(&self, server_id: &str) -> Response {
        let entry = json!({"route": REGISTER, "reason": "conflict", "server_id": server_id});
        let audit = Arc::clone(&self.state.audit);
        let appended = tokio::task::spawn_blocking(move || audit.append("refused", entry)).await;
        match appended {
            Ok(Ok(_)) => {}
            Ok(Err(error)) => tracing::warn!(%error, "a refused registration was not logged"),
            Err(error) => tracing::warn!(%error, "a refused registration was not logged"),
        }
        refuse(StatusCode::CONFLICT, "conflict")
    }
}

#[derive(Deserialize)]
struct HelloQuery {
    nonce: String,
}

async fn hello(State(control): State<Control>, Query(query): Query<HelloQuery>) -> Response {
    let nonce = query.nonce;
    if nonce.len() != 32 || !nonce.bytes().all(|b| b.is_ascii_hexdigit()) {
        return refuse(StatusCode::BAD_REQUEST, "invalid");
    }
    let Some(kid) = control.state.signer.kid() else {
        return refuse(StatusCode::SERVICE_UNAVAILABLE, "unavailable");
    };
    let body = HelloBody {
        v: 1,
        kid,
        nonce,
        origin: control.origin(),
        control_port: control.port,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        protocol: PROTOCOL,
        pid: std::process::id(),
        iat: unix_seconds(),
    };
    let signed = serde_json::to_vec(&body)
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            control
                .state
                .signer
                .sign(TYPE_HELLO, &bytes)
                .map_err(|error| error.to_string())
        });
    match signed {
        Ok(envelope) => ([(CONTENT_TYPE, "application/json")], envelope).into_response(),
        Err(error) => {
            tracing::warn!(%error, "hello was not signed");
            refuse(StatusCode::SERVICE_UNAVAILABLE, "unavailable")
        }
    }
}

fn unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

async fn register(State(control): State<Control>, body: Bytes) -> Response {
    let Ok(request) = proto::from_slice::<RegisterRequest>(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "invalid");
    };
    if !well_formed(&request) {
        return refuse(StatusCode::BAD_REQUEST, "invalid");
    }
    if control
        .sessions
        .conflicts(&request.server_id, &request.gate_secret)
    {
        return control.refuse_conflict(&request.server_id).await;
    }
    // The secret goes to the port only once the listener proved it holds it.
    let client = match super::client::SessionClient::connect(
        request.port,
        &request.server_id,
        &request.epoch,
        &request.gate_secret,
    )
    .await
    {
        Ok(client) => client,
        Err(ClientError::Identity) => return refuse(StatusCode::FORBIDDEN, "identity"),
        Err(_) => return refuse(StatusCode::BAD_GATEWAY, "unavailable"),
    };
    match control.sessions.admit(&request, client) {
        Admit::Added => axum::Json(json!({"schema_version": 1})).into_response(),
        Admit::Conflict => control.refuse_conflict(&request.server_id).await,
    }
}

/// The shape a registration must have before anything is contacted.
fn well_formed(request: &RegisterRequest) -> bool {
    let id_char = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    // The id becomes the host label of the session's origin.
    let label = |id: &str| {
        (1..=63).contains(&id.len())
            && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !id.starts_with('-')
            && !id.ends_with('-')
    };
    label(&request.server_id)
        && (1..=64).contains(&request.epoch.len())
        && request.epoch.chars().all(id_char)
        && request.port >= MIN_PORT
        && (1..=256).contains(&request.gate_secret.len())
        && request.gate_secret.bytes().all(|b| b.is_ascii_graphic())
        && request.worktree.len() <= 4096
        && request.common_dir.len() <= 4096
}

fn server_ref(body: &[u8]) -> Option<String> {
    proto::from_slice::<ServerRef>(body)
        .ok()
        .map(|reference| reference.server_id)
}

async fn heartbeat(State(control): State<Control>, body: Bytes) -> Response {
    let Some(server_id) = server_ref(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "invalid");
    };
    if control.sessions.heartbeat(&server_id) {
        axum::Json(json!({"schema_version": 1})).into_response()
    } else {
        refuse(StatusCode::NOT_FOUND, "not_found")
    }
}

async fn unregister(State(control): State<Control>, body: Bytes) -> Response {
    let Some(server_id) = server_ref(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "invalid");
    };
    control.sessions.remove(&server_id);
    axum::Json(json!({"schema_version": 1})).into_response()
}

async fn status(State(control): State<Control>) -> Response {
    let config = &control.state.config;
    let port = config.port();
    let mut hosts = match config.host_mode() {
        HostMode::Auto => vec![
            format!("hex-gate.localhost:{port}"),
            format!("localhost:{port}"),
        ],
        HostMode::Localhost => vec![format!("localhost:{port}")],
    };
    hosts.extend(config.allowed_hosts());
    let kid = control.state.signer.kid();
    let TrustStatus {
        trust_seq,
        pin_kid,
        audit,
    } = control
        .keys
        .as_ref()
        .map_or_else(TrustStatus::default, |keys| keys.status());
    let object = StatusObject {
        running: true,
        reachable: true,
        version: Some(env!("CARGO_PKG_VERSION").to_owned()),
        protocol: Some(PROTOCOL),
        pid: Some(std::process::id()),
        origin: Some(control.origin()),
        hosts: Some(hosts),
        control_port: Some(control.port),
        state: Some(Lifecycle::Running),
        key: Some(if kid.is_some() {
            KeyState::Ok
        } else {
            KeyState::Missing
        }),
        kid,
        trust_seq,
        pin_kid,
        pairings: control.pairing.as_ref().map_or_else(Vec::new, |pairing| {
            pairing.list().into_iter().map(status_pairing).collect()
        }),
        sessions: control.sessions.rows(),
        audit,
        pairing_stalled: control
            .pairing
            .as_ref()
            .is_some_and(|pairing| pairing.stalled()),
    };
    axum::Json(object).into_response()
}

fn unavailable() -> Response {
    refuse(StatusCode::SERVICE_UNAVAILABLE, "unavailable")
}

fn invalid() -> Response {
    refuse(StatusCode::BAD_REQUEST, "invalid")
}

fn status_pairing(info: PairingInfo) -> StatusPairing {
    StatusPairing {
        id: info.id,
        origin: info.origin,
        created: info.created,
        last_seen: info.last_seen,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Auto,
    Manual,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PairRequest {
    mode: Mode,
}

/// `auto` opens the pairing page and answers whether a browser got it;
/// `manual` opens nothing and answers the code and the addresses to type it at.
async fn pair(State(control): State<Control>, body: Bytes) -> Response {
    let Some(pairing) = control.pairing.clone() else {
        return unavailable();
    };
    let Ok(request) = proto::from_slice::<PairRequest>(&body) else {
        return invalid();
    };
    match request.mode {
        Mode::Manual => {
            let offer = pairing.manual_offer();
            axum::Json(json!({"opened": false, "code": offer.code, "urls": offer.urls}))
                .into_response()
        }
        Mode::Auto => {
            match tokio::task::spawn_blocking(move || pairing.offer(Trigger::Cli)).await {
                Ok(offer) => axum::Json(json!({
                    "opened": matches!(offer, Offer::Opened { .. }),
                    "code": null,
                    "urls": [],
                }))
                .into_response(),
                Err(_) => unavailable(),
            }
        }
    }
}

#[derive(Deserialize)]
struct CodeQuery {
    code: String,
}

/// Holds the request until a browser has typed `code`, then answers who it
/// is; 204 when the hold runs out first.
async fn pending(State(control): State<Control>, Query(query): Query<CodeQuery>) -> Response {
    let Some(pairing) = control.pairing.clone() else {
        return unavailable();
    };
    if query.code.len() > MAX_NAME {
        return invalid();
    }
    let deadline = Instant::now() + control.pending_hold;
    loop {
        if let Some(browser) = pairing.pending_manual(&query.code) {
            let ua: String = browser.ua.chars().take(PENDING_UA).collect();
            return axum::Json(json!({"ua": ua, "origin": browser.origin})).into_response();
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return StatusCode::NO_CONTENT.into_response();
        }
        sleep(PENDING_POLL.min(left)).await;
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfirmRequest {
    code: String,
    accept: bool,
}

async fn confirm(State(control): State<Control>, body: Bytes) -> Response {
    let Some(pairing) = control.pairing.as_ref() else {
        return unavailable();
    };
    let Ok(request) = proto::from_slice::<ConfirmRequest>(&body) else {
        return invalid();
    };
    if request.code.len() > MAX_NAME {
        return invalid();
    }
    match pairing.confirm_manual(&request.code, request.accept) {
        Ok(()) => axum::Json(json!({"schema_version": 1})).into_response(),
        Err(ManualError::NotPending) => refuse(StatusCode::NOT_FOUND, "not_pending"),
        Err(ManualError::Random(_)) => unavailable(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnpairRequest {
    ids: Option<Vec<String>>,
    all: Option<bool>,
}

/// Ends the named pairings, or every one, and answers what was there.
async fn unpair(State(control): State<Control>, body: Bytes) -> Response {
    let Some(pairing) = control.pairing.clone() else {
        return unavailable();
    };
    let Ok(request) = proto::from_slice::<UnpairRequest>(&body) else {
        return invalid();
    };
    let ids = match (request.ids, request.all) {
        (Some(ids), None) if ids.iter().all(|id| id.len() <= MAX_NAME) => Some(ids),
        (None, Some(true)) => None,
        _ => return invalid(),
    };
    let ended = tokio::task::spawn_blocking(move || end_pairings(&pairing, ids.as_deref())).await;
    match ended {
        Ok(Ok(removed)) => axum::Json(json!({"removed": removed})).into_response(),
        Ok(Err(error)) => {
            tracing::warn!(%error, "pairings were not ended");
            unavailable()
        }
        Err(_) => unavailable(),
    }
}

/// The listed pairings that `ids` names (every one for `None`), ended.
/// A pairing made between the list and the end is ended but not reported.
/// Nothing is ended when the pairings file cannot be written.
fn end_pairings(
    pairing: &Pairing,
    ids: Option<&[String]>,
) -> Result<Vec<StatusPairing>, PairError> {
    let removed = pairing
        .list()
        .into_iter()
        .filter(|info| ids.is_none_or(|ids| ids.contains(&info.id)))
        .map(status_pairing)
        .collect();
    match ids {
        Some(ids) => pairing.unpair(ids)?,
        None => pairing.unpair_all()?,
    };
    Ok(removed)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResetRequest {
    confirm: String,
}

async fn key_reset(State(control): State<Control>, body: Bytes) -> Response {
    let Some(keys) = control.keys.clone() else {
        return unavailable();
    };
    let Ok(request) = proto::from_slice::<ResetRequest>(&body) else {
        return invalid();
    };
    match tokio::task::spawn_blocking(move || keys.reset(&request.confirm)).await {
        Ok(Ok(reset)) => axum::Json(reset).into_response(),
        Ok(Err(KeyError::Confirm)) => refuse(StatusCode::CONFLICT, "confirm"),
        Ok(Err(KeyError::Unavailable(why))) => {
            tracing::warn!(%why, "the key was not reset");
            unavailable()
        }
        Err(_) => unavailable(),
    }
}

/// Starts the daemon's drain; the hook returns at once and the drain goes on
/// behind it, so a replacing `start` waits on the lock, not on this answer.
///
/// The body is read although it carries nothing: an answer sent before it
/// arrives closes the connection under it, and the reset that follows can
/// destroy the answer before the caller reads it.
async fn drain(State(control): State<Control>, _body: Bytes) -> Response {
    let Some(hook) = control.drain.as_ref() else {
        return unavailable();
    };
    hook();
    axum::Json(json!({"schema_version": 1, "draining": true})).into_response()
}
