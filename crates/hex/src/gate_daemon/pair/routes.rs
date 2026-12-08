//! The HTTP routes of pairing. Each handler runs on a blocking thread: it
//! touches state files and the opener. The origin layer wraps these routes
//! in the daemon, so a request arrives here already admitted.

use std::sync::Arc;
use std::time::Duration;

use crate::gate::proto::{PairMethod, RefusedEntry, RevokeReason};
use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::header::{CONTENT_TYPE, COOKIE, HOST, SET_COOKIE, USER_AGENT};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::{any, get, post};
use serde_json::{Map, Value, json};

use super::manual::{self, Polled, Submitted};
use super::page::{
    self, conflict, forbidden, html, internal, invalid, json_reply, rate_limited, unauthorized,
    unavailable, with_metas,
};
use super::stores::{Finish, PendingBrowser};
use super::terminal::tame;
use super::{
    CHALLENGE_TTL_MS, EXPIRY_MS, Effects, Inner, MAX_PAIRINGS, Offer, Pairing, Record,
    SEEN_SAVE_MS, Skip, TOKEN_TTL_MS, Trigger, crypto, fields, files, proof,
};
use crate::gate_daemon::state::HostKind;

const MAX_BODY: usize = 16 * 1024;
const UA_STORED: usize = 120;
const COOKIE_NAME: &str = "hex_gate";
const COOKIE_MAX_AGE: u64 = 2_592_000;
const MANUAL_HINT: &str = "`pair --manual` pairs a browser without opening one";

const PATHS: [&str; 7] = [
    "/pair",
    "/pair/request",
    "/pair/finish",
    "/pair/renew",
    "/pair/lost",
    "/api/v1/challenge",
    "/api/v1/repair",
];

pub(super) fn router(pairing: Arc<Pairing>) -> Router {
    Router::new()
        .route("/pair", get(manual_page).post(post_pair))
        .route("/pair/request", post(request))
        .route("/pair/finish", post(finish))
        .route("/pair/renew", post(renew))
        .route("/pair/lost", get(lost))
        .route("/api/v1/challenge", post(challenge))
        .route("/api/v1/repair", post(repair))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .with_state(pairing)
}

/// The routes when the pairing module could not start: each answers 503.
pub(super) fn unavailable_router() -> Router {
    async fn down() -> Response {
        unavailable(
            "pairing is not available",
            "the gate's state directory could not be read; see the daemon log",
        )
    }
    PATHS
        .iter()
        .fold(Router::new(), |router, path| router.route(path, any(down)))
}

/// Runs `work` on a blocking thread; a panic in it is a 500.
async fn blocking<F>(pairing: Arc<Pairing>, work: F) -> Response
where
    F: FnOnce(&Pairing) -> Response + Send + 'static,
{
    tokio::task::spawn_blocking(move || work(&pairing))
        .await
        .unwrap_or_else(|_| internal("the request failed"))
}

async fn manual_page(State(pairing): State<Arc<Pairing>>, headers: HeaderMap) -> Response {
    blocking(pairing, move |p| manual_page_sync(p, &headers)).await
}

async fn post_pair(
    State(pairing): State<Arc<Pairing>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    blocking(pairing, move |p| post_pair_sync(p, &headers, &body)).await
}

async fn request(State(pairing): State<Arc<Pairing>>, headers: HeaderMap) -> Response {
    blocking(pairing, move |p| request_sync(p, &headers)).await
}

async fn finish(State(pairing): State<Arc<Pairing>>, headers: HeaderMap, body: Bytes) -> Response {
    blocking(pairing, move |p| finish_sync(p, &headers, &body)).await
}

async fn renew(State(pairing): State<Arc<Pairing>>, headers: HeaderMap, body: Bytes) -> Response {
    blocking(pairing, move |p| renew_sync(p, &headers, &body)).await
}

async fn lost(State(pairing): State<Arc<Pairing>>, headers: HeaderMap) -> Response {
    blocking(pairing, move |p| lost_sync(p, &headers)).await
}

async fn challenge(State(pairing): State<Arc<Pairing>>, headers: HeaderMap) -> Response {
    blocking(pairing, move |p| challenge_sync(p, &headers)).await
}

async fn repair(State(pairing): State<Arc<Pairing>>, headers: HeaderMap) -> Response {
    blocking(pairing, move |p| repair_sync(p, &headers)).await
}

// ------------------------------------------------------------- the request

/// The origin a request came to: `http://` and its `Host`, when the `Host`
/// names the gate host, `localhost` or an `allowed_host`.
fn origin_of(pairing: &Pairing, headers: &HeaderMap) -> Result<String, Response> {
    let host = headers
        .get(HOST)
        .and_then(|value| value.to_str().ok())
        .ok_or_else(forbidden)?;
    match pairing.hosts.classify(host) {
        HostKind::Gate | HostKind::Localhost | HostKind::Allowed => {
            Ok(format!("http://{}", host.to_ascii_lowercase()))
        }
        HostKind::Session(_) | HostKind::Unknown => Err(forbidden()),
    }
}

fn agent(headers: &HeaderMap) -> String {
    headers.get(USER_AGENT).map_or_else(String::new, |value| {
        tame(&String::from_utf8_lossy(value.as_bytes()), UA_STORED)
    })
}

fn content_type(headers: &HeaderMap) -> String {
    headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map_or_else(String::new, str::to_ascii_lowercase)
}

/// The JSON object a request carries; a duplicate key is refused.
fn json_object(body: &[u8]) -> Result<Map<String, Value>, Response> {
    match crate::gate::proto::from_slice::<Value>(body) {
        Ok(Value::Object(object)) => Ok(object),
        _ => Err(invalid("the body must be one JSON object")),
    }
}

/// The value of `name` in a form body, decoded.
fn form_field(body: &[u8], name: &str) -> Option<String> {
    let text = std::str::from_utf8(body).ok()?;
    text.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (percent_decode(key) == name).then(|| percent_decode(value))
    })
}

fn percent_decode(text: &str) -> String {
    let mut bytes = text.bytes();
    let mut out = Vec::new();
    while let Some(byte) = bytes.next() {
        match byte {
            b'+' => out.push(b' '),
            b'%' => {
                let digit = |byte: Option<u8>| byte.and_then(|b| char::from(b).to_digit(16));
                match (digit(bytes.next()), digit(bytes.next())) {
                    (Some(high), Some(low)) => {
                        out.push(u8::try_from(high * 16 + low).unwrap_or(b'?'));
                    }
                    _ => out.push(b'?'),
                }
            }
            other => out.push(other),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ------------------------------------------------------------ the cookie

/// Every `hex_gate` value the request carries, at most eight.
fn cookie_values(headers: &HeaderMap) -> Vec<String> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter(|(name, _)| *name == COOKIE_NAME)
        .map(|(_, value)| value.to_owned())
        .take(8)
        .collect()
}

/// `response` with the gate cookie set to `value` for another 30 days.
pub(crate) fn with_cookie(mut response: Response, value: &str) -> Response {
    let line = format!(
        "{COOKIE_NAME}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={COOKIE_MAX_AGE}"
    );
    if let Ok(line) = HeaderValue::from_str(&line) {
        response.headers_mut().insert(SET_COOKIE, line);
    }
    response
}

/// A browser the cookie vouches for.
struct Authed {
    id: String,
    cookie: String,
}

/// The pairing a request's cookie names, if any value matches a stored hash.
/// A use refreshes `last_seen`, and the file is rewritten at most hourly.
fn authenticate(pairing: &Pairing, headers: &HeaderMap) -> Option<Authed> {
    let values = cookie_values(headers);
    if values.is_empty() {
        return None;
    }
    let now = pairing.now();
    let mut inner = pairing.lock();
    let (at, cookie) = values.into_iter().find_map(|value| {
        let hash = crypto::sha256_hex(&value);
        inner
            .records
            .iter()
            .position(|record| {
                crypto::same(&record.cookie_sha256, &hash)
                    && now.saturating_sub(record.last_seen_ms) < EXPIRY_MS
            })
            .map(|at| (at, value))
    })?;
    let record = inner.records.get_mut(at)?;
    record.last_seen_ms = now;
    let id = record.id.clone();
    if now.saturating_sub(inner.seen_saved_at) >= SEEN_SAVE_MS {
        pairing.save_records(&inner);
        inner.seen_saved_at = now;
    }
    Some(Authed { id, cookie })
}

impl crate::gate_daemon::overview::Browsers for Pairing {
    fn authenticate(&self, headers: &HeaderMap) -> Option<String> {
        authenticate(self, headers).map(|authed| authed.id)
    }

    fn cookie(&self, headers: &HeaderMap) -> Option<String> {
        authenticate(self, headers).map(|authed| authed.cookie)
    }

    fn verify_proof(
        &self,
        pairing: &str,
        purpose: &str,
        binding: &str,
        nonce: &str,
        signature: &str,
    ) -> Result<(), super::ProofError> {
        Pairing::verify_proof(self, pairing, purpose, binding, nonce, signature)
    }
}

fn not_paired() -> Response {
    unauthorized("this browser is not paired")
}

// ------------------------------------------------------------ the pages

fn gate_page(built: Result<String, hex_ui::gate::PageError>, metas: &[(&str, &str)]) -> Response {
    match built {
        Ok(page) => html(StatusCode::OK, with_metas(&page, metas)),
        Err(error) => {
            tracing::error!(%error, "a pairing page was not built");
            internal("the page is not available")
        }
    }
}

fn manual_page_sync(pairing: &Pairing, headers: &HeaderMap) -> Response {
    if let Err(response) = origin_of(pairing, headers) {
        return response;
    }
    gate_page(hex_ui::gate::pair_page(), &[("hex-mode", "manual")])
}

fn lost_sync(pairing: &Pairing, headers: &HeaderMap) -> Response {
    if let Err(response) = origin_of(pairing, headers) {
        return response;
    }
    let Some(authed) = authenticate(pairing, headers) else {
        return match hex_ui::gate::unauthorised_page() {
            Ok(page) => html(StatusCode::UNAUTHORIZED, page),
            Err(_) => not_paired(),
        };
    };
    with_cookie(
        gate_page(hex_ui::gate::lost_key_page(), &[("hex-mode", "lost")]),
        &authed.cookie,
    )
}

// ------------------------------------------------------------ offers

fn offered(offer: &Offer, retry_after: u64) -> Response {
    match offer {
        Offer::Opened { .. } => json_reply(StatusCode::ACCEPTED, &json!({"state": "opened"})),
        Offer::Skipped(Skip::Platform(why)) => conflict(why.reason(), MANUAL_HINT),
        Offer::Skipped(Skip::Recent) => rate_limited("a page was opened a moment ago", retry_after),
        Offer::Skipped(Skip::OpenFailed | Skip::Paired) => {
            unavailable("no browser could be opened", MANUAL_HINT)
        }
    }
}

fn request_sync(pairing: &Pairing, headers: &HeaderMap) -> Response {
    if let Err(response) = origin_of(pairing, headers) {
        return response;
    }
    offered(&pairing.offer(Trigger::Click), 60)
}

fn repair_sync(pairing: &Pairing, headers: &HeaderMap) -> Response {
    if let Err(response) = origin_of(pairing, headers) {
        return response;
    }
    let Some(authed) = authenticate(pairing, headers) else {
        return not_paired();
    };
    let replaces = authed.id;
    offered(&pairing.offer(Trigger::Repair { replaces }), 300)
}

// ------------------------------------------------------------ POST /pair

fn post_pair_sync(pairing: &Pairing, headers: &HeaderMap, body: &[u8]) -> Response {
    let origin = match origin_of(pairing, headers) {
        Ok(origin) => origin,
        Err(response) => return response,
    };
    let now = pairing.now();
    let mut effects = Effects::default();
    let mut inner = pairing.lock();
    note_post(pairing, &mut inner, now);
    let kind = content_type(headers);
    let response = if kind.starts_with("application/x-www-form-urlencoded") {
        auto_submit(&mut inner, &origin, body, now)
    } else if kind.starts_with("application/json") {
        manual_request(&mut inner, &mut effects, &origin, headers, body, now)
    } else {
        invalid("send the code as a form or as JSON")
    };
    drop(inner);
    pairing.announce(effects);
    response
}

/// Notes that a browser posted to `/pair`, whatever it posted.
fn note_post(pairing: &Pairing, inner: &mut Inner, now: u64) {
    let first_since_offer = inner
        .offers
        .last_post_at
        .is_none_or(|post| Some(post) < inner.offers.last_offer_at);
    inner.offers.last_post_at = Some(now);
    if first_since_offer {
        files::save_offer(&pairing.settings.state_dir, inner.offers);
    }
}

/// A refused code: counts a failure, and the thirtieth locks `/pair`.
fn wrong_code(inner: &mut Inner, effects: &mut Effects, now: u64) -> Response {
    if inner.limiter.fail(now) {
        effects.audit.push((
            "refused",
            fields(&RefusedEntry {
                route: "/pair".to_owned(),
                reason: "locked".to_owned(),
                decision_id: None,
                pairing: None,
            }),
        ));
    }
    unauthorized("that code is not valid")
}

fn full() -> Response {
    conflict(
        "this gate already holds 32 pairings: unpair one first",
        "unpair one first",
    )
}

fn auto_submit(inner: &mut Inner, origin: &str, body: &[u8], now: u64) -> Response {
    let Some(code) = form_field(body, "code") else {
        return invalid("the form carries no code");
    };
    // The auto code is 256 random bits, so a wrong one is not guessing: it
    // spends no attempt and counts no failure. Counting it would let any page
    // that can POST a form lock the owner out of pairing.
    let Some(entry) = inner.pages.take(&crypto::sha256_hex(&code), now) else {
        return unauthorized("that code is not valid");
    };
    files::remove_page(&entry.file);
    if entry.replaces.is_none() && inner.records.len() >= MAX_PAIRINGS {
        return full();
    }
    let Ok(token) = crypto::secret::<32>() else {
        return internal("no random bytes");
    };
    let method = if entry.replaces.is_some() {
        PairMethod::Repair
    } else {
        PairMethod::Auto
    };
    let gone = inner.tokens.put(
        crypto::sha256_hex(&token),
        now + TOKEN_TTL_MS,
        Finish {
            origin: origin.to_owned(),
            method,
            replaces: entry.replaces,
        },
        now,
    );
    drop(gone);
    gate_page(
        hex_ui::gate::pair_page(),
        &[("hex-mode", "auto"), ("hex-finish", &token)],
    )
}

fn manual_request(
    inner: &mut Inner,
    effects: &mut Effects,
    origin: &str,
    headers: &HeaderMap,
    body: &[u8],
    now: u64,
) -> Response {
    let object = match json_object(body) {
        Ok(object) => object,
        Err(response) => return response,
    };
    if let Some(ticket) = object.get("ticket").and_then(Value::as_str) {
        return match manual::poll(inner, ticket, now) {
            Polled::Waiting => json_reply(StatusCode::ACCEPTED, &json!({"state": "waiting"})),
            Polled::Approved(token) => json_reply(
                StatusCode::OK,
                &json!({"state": "approved", "finish": token}),
            ),
            Polled::Refused => page::refuse(
                StatusCode::FORBIDDEN,
                "unauthorized",
                "the pairing was refused at the terminal",
                None,
                None,
            ),
            Polled::Unknown => unauthorized("that ticket is not valid"),
        };
    }
    let Some(code) = object.get("code").and_then(Value::as_str) else {
        return invalid("the body carries no code or ticket");
    };
    if let Err(wait) = inner.limiter.admit(now) {
        return rate_limited("too many pairing attempts", wait);
    }
    let browser = PendingBrowser {
        ua: agent(headers),
        origin: origin.to_owned(),
    };
    match manual::submit(inner, code, browser, now) {
        Ok(Submitted::Waiting(ticket)) => json_reply(
            StatusCode::ACCEPTED,
            &json!({"state": "waiting", "ticket": ticket}),
        ),
        Ok(Submitted::Wrong) => wrong_code(inner, effects, now),
        Err(_) => internal("no random bytes"),
    }
}

// --------------------------------------------------------- finish, renew

fn paired_reply(id: &str, cookie: &str) -> Response {
    with_cookie(
        json_reply(StatusCode::OK, &json!({"schema_version": 1, "pairing": id})),
        cookie,
    )
}

fn finish_sync(pairing: &Pairing, headers: &HeaderMap, body: &[u8]) -> Response {
    if let Err(response) = origin_of(pairing, headers) {
        return response;
    }
    let object = match json_object(body) {
        Ok(object) => object,
        Err(response) => return response,
    };
    let token = object
        .get("token")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let now = pairing.now();
    let mut effects = Effects::default();
    let mut inner = pairing.lock();
    let Some(entry) = inner.tokens.take(&crypto::sha256_hex(token), now) else {
        return unauthorized("that finish token is not valid");
    };
    let jwk = match proof::parse_jwk(object.get("jwk").unwrap_or(&Value::Null)) {
        Ok(jwk) => jwk,
        Err(error) => return invalid(&format!("the device key is refused: {error}")),
    };
    if entry.replaces.is_none() && inner.records.len() >= MAX_PAIRINGS {
        return full();
    }
    let Ok(cookie) = crypto::secret::<32>() else {
        return internal("no random bytes");
    };
    let id = format!("p{}", crate::ulid::next());
    let mut next = inner.records.clone();
    effects.pair(&id, &entry.origin, entry.method);
    if let Some(old) = &entry.replaces
        && let Some(at) = next.iter().position(|record| &record.id == old)
    {
        next.remove(at);
        effects.revoked(old, RevokeReason::Unpair);
    }
    next.push(Record {
        id: id.clone(),
        origin: entry.origin,
        created_ms: now,
        last_seen_ms: now,
        cookie_sha256: crypto::sha256_hex(&cookie),
        jwk,
        ua: agent(headers),
    });
    if let Err(error) = files::save(&pairing.settings.state_dir, &next) {
        tracing::error!(%error, "the pairings file was not written");
        return internal("the pairing could not be saved");
    }
    inner.records = next;
    drop(inner);
    pairing.announce(effects);
    paired_reply(&id, &cookie)
}

/// A challenge for `id`: the nonce and its expiry in unix seconds.
fn issue_challenge(pairing: &Pairing, id: &str) -> Response {
    let now = pairing.now();
    let Ok(nonce) = crypto::secret::<24>() else {
        return internal("no random bytes");
    };
    let expires = now + CHALLENGE_TTL_MS;
    let gone = pairing
        .lock()
        .challenges
        .put(nonce.clone(), expires, id.to_owned(), now);
    drop(gone);
    json_reply(
        StatusCode::OK,
        &json!({"nonce": nonce, "exp": Duration::from_millis(expires).as_secs()}),
    )
}

fn challenge_sync(pairing: &Pairing, headers: &HeaderMap) -> Response {
    if let Err(response) = origin_of(pairing, headers) {
        return response;
    }
    match authenticate(pairing, headers) {
        Some(authed) => issue_challenge(pairing, &authed.id),
        None => not_paired(),
    }
}

fn renew_sync(pairing: &Pairing, headers: &HeaderMap, body: &[u8]) -> Response {
    if let Err(response) = origin_of(pairing, headers) {
        return response;
    }
    let object = match json_object(body) {
        Ok(object) => object,
        Err(response) => return response,
    };
    let text = |name: &str| object.get(name).and_then(Value::as_str);
    let Some(id) = text("pairing") else {
        return invalid("the body names no pairing");
    };
    let now = pairing.now();
    let Some(nonce) = text("nonce") else {
        let known =
            pairing.lock().records.iter().any(|record| {
                record.id == id && now.saturating_sub(record.last_seen_ms) < EXPIRY_MS
            });
        return if known {
            issue_challenge(pairing, id)
        } else {
            unauthorized("no such pairing")
        };
    };
    if pairing
        .verify_proof(
            id,
            "renew",
            id,
            nonce,
            text("signature").unwrap_or_default(),
        )
        .is_err()
    {
        return unauthorized("the proof does not verify");
    }
    reissue(pairing, id, now)
}

/// A new cookie for the pairing `id`; the old one stops working.
fn reissue(pairing: &Pairing, id: &str, now: u64) -> Response {
    let Ok(cookie) = crypto::secret::<32>() else {
        return internal("no random bytes");
    };
    let mut effects = Effects::default();
    let mut inner = pairing.lock();
    let mut next = inner.records.clone();
    let Some(record) = next.iter_mut().find(|record| record.id == id) else {
        return unauthorized("no such pairing");
    };
    record.cookie_sha256 = crypto::sha256_hex(&cookie);
    record.last_seen_ms = now;
    effects.pair(id, &record.origin, PairMethod::Renew);
    if let Err(error) = files::save(&pairing.settings.state_dir, &next) {
        tracing::error!(%error, "the pairings file was not written");
        return internal("the cookie could not be saved");
    }
    inner.records = next;
    drop(inner);
    pairing.announce(effects);
    paired_reply(id, &cookie)
}
