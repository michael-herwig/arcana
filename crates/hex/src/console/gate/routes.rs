//! The session's `/gate/v1` routes (C-3311): the identity challenge, the
//! per-session bearer, the summary and subject answers, the relayed reads and
//! the input and consent posts. The gate daemon is their only client.

use std::sync::Arc;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Request, State};
use axum::handler::Handler;
use axum::http::header::ORIGIN;
use axum::http::{Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::any_service;
use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine as _};
use serde::Serialize;

use super::consent;
use super::input::{self, Link};
use crate::console::ConsoleState;
use crate::console::error::Error;
use crate::console::http::{self, failure};
use crate::console::inbox::InboxFilter;
use crate::console::model::InboxState;
use crate::gate::proto::{
    Api, DecisionClass, IdentityResponse, InboxCount, SessionSummary, SummaryDecision,
};
use crate::queue::fold;
use crate::queue::session;
use crate::queue::store;
use crate::queue::types::{Class, Folded, MAX_RECORD_BYTES, State as RecordState};
use crate::rundir::RunDir;
use crate::ulid::valid_record_id;

/// A post body over this many bytes is refused with 413: the browser's 16 KiB
/// frame cap plus room for the signed envelope the daemon wraps it in.
const BODY_MAX: usize = 24 * 1024;
/// A summary lists at most this many decisions.
const SUMMARY_MAX: usize = 50;
/// A summary title is cut at this many characters.
const TITLE_MAX: usize = 200;
/// Version of every body this module answers with.
const SCHEMA_VERSION: u32 = 1;

/// The handler of every `/gate/v1/*` request. A session the daemon has not
/// armed answers 503 on every route, the identity challenge included, because
/// it holds no secret to prove.
pub(super) async fn serve(State(state): State<Arc<ConsoleState>>, request: Request) -> Response {
    let Some(link) = input::armed(&state) else {
        return failure(Error::unavailable(
            "this session is not registered with the gate daemon",
        ));
    };
    let rest = request
        .uri()
        .path()
        .strip_prefix("/gate/v1/")
        .unwrap_or_default()
        .to_owned();
    if request.method() == Method::GET && rest == "identity" {
        return identity(&state, &link, request.uri().query());
    }
    if !link.bearer_ok(request.headers()) {
        return failure(Error::unauthorized(
            "the gate secret is missing or does not match this session",
        ));
    }
    match (request.method(), rest.as_str()) {
        (&Method::GET, "summary") => {
            blocking(move || summary(&state, &link).map(|body| Json(body).into_response())).await
        }
        (&Method::GET, "c/ws/v1") => {
            if origin_ok(&state, &request) {
                relay(&state, request, "ws/v1").await
            } else {
                failure(Error::policy("the Origin does not match this console"))
            }
        }
        (&Method::GET, path) if path.starts_with("c/") => {
            let target = path.strip_prefix("c/").unwrap_or_default().to_owned();
            relay(&state, request, &target).await
        }
        (&Method::GET, path) if path.starts_with("subject/") => {
            let id = path.strip_prefix("subject/").unwrap_or_default().to_owned();
            blocking(move || subject(&state, &id).map(|body| Json(body).into_response())).await
        }
        (&Method::POST, "input") => match bounded(request).await {
            Ok(body) => {
                let work = move || {
                    let ack = input::receive(&state, &link, &body);
                    let status = ack
                        .error
                        .as_ref()
                        .map_or(200, |error| error.class.http_status());
                    (
                        StatusCode::from_u16(status).unwrap_or(StatusCode::OK),
                        Json(ack),
                    )
                        .into_response()
                };
                blocking(move || Ok(work())).await
            }
            Err(response) => response,
        },
        (&Method::POST, "consent") => consent_post(&state, link, request).await,
        _ => failure(Error::not_found("no such gate route")),
    }
}

/// Runs blocking store work off the async threads.
async fn blocking(work: impl FnOnce() -> Result<Response, Error> + Send + 'static) -> Response {
    match tokio::task::spawn_blocking(work).await {
        Ok(Ok(response)) => response,
        Ok(Err(error)) => failure(error),
        Err(_) => failure(Error::internal("the request task failed")),
    }
}

/// Reads a post body under [`BODY_MAX`]; a longer one is a 413.
async fn bounded(request: Request) -> Result<Bytes, Response> {
    axum::body::to_bytes(request.into_body(), BODY_MAX)
        .await
        .map_err(|_| {
            (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(Error::invalid_input("the request body is over 24 KiB").to_body()),
            )
                .into_response()
        })
}

// --- identity ------------------------------------------------------------------

/// `GET /identity?challenge=<32 hex>`: proves this listener holds the
/// session's secret, before the daemon sends it.
fn identity(state: &ConsoleState, link: &Link, query: Option<&str>) -> Response {
    let challenge = query
        .and_then(|query| {
            query
                .split('&')
                .find_map(|pair| pair.strip_prefix("challenge="))
        })
        .filter(|value| value.len() == 32 && value.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let Some(challenge) = challenge else {
        return failure(Error::invalid_input("`challenge` is 32 hexadecimal digits"));
    };
    let config = &state.config;
    Json(IdentityResponse {
        schema_version: SCHEMA_VERSION,
        server_id: config.server_id.clone(),
        epoch: config.epoch.clone(),
        api: Api {
            ws: 1,
            hook: 1,
            gate: 1,
        },
        proof: link.proof(challenge, &config.server_id, &config.epoch, state.port()),
    })
    .into_response()
}

// --- summary and subject -------------------------------------------------------

/// The decisions that still wait for an answer, oldest first; those of the other
/// live goal loops are left out (`adr_0036` C-3606).
fn open_decisions(state: &ConsoleState) -> Result<Vec<Folded>, Error> {
    let records = store::read_all(&state.config.common_dir)
        .map_err(|error| Error::unavailable(error.to_string()))?;
    let client = state.session.snapshot().session_id;
    let current = session::current(&state.config.worktree, client.as_deref())
        .map_err(|error| Error::unavailable(error.to_string()))?;
    let hidden = session::other_goals(&state.config.common_dir, current.as_ref());
    let mut open: Vec<Folded> = fold::fold_all(&records, &fold::now())
        .map_err(|error| Error::unavailable(error.to_string()))?
        .into_iter()
        .filter(|record| matches!(record.state, RecordState::Parked | RecordState::Assumed))
        .filter(|record| !hidden.contains(&record.question.goal))
        .collect();
    open.sort_by(|a, b| {
        (&a.question.created, &a.question.id).cmp(&(&b.question.created, &b.question.id))
    });
    Ok(open)
}

fn summary(state: &ConsoleState, link: &Link) -> Result<SessionSummary, Error> {
    let open = open_decisions(state)?;
    let session = state.session.snapshot();
    let pending = state.inbox.list(&InboxFilter {
        state: Some(InboxState::Pending),
        limit: 1,
        cursor: None,
    })?;
    Ok(SessionSummary {
        schema_version: SCHEMA_VERSION,
        server_id: state.config.server_id.clone(),
        session_id: session.session_id,
        worktree: state.config.worktree.to_string_lossy().into_owned(),
        client: link.client().clone(),
        state: word(&session.state),
        read_only: state.config.read_only,
        decisions: open
            .iter()
            .take(SUMMARY_MAX)
            .map(|record| SummaryDecision {
                id: record.question.id.clone(),
                class: match record.question.class {
                    Class::TwoWay => DecisionClass::TwoWay,
                    Class::OneWay => DecisionClass::OneWay,
                },
                title: record.question.question.chars().take(TITLE_MAX).collect(),
                created: record.question.created.clone(),
            })
            .collect(),
        inbox: InboxCount {
            pending: u32::try_from(pending.total).unwrap_or(u32::MAX),
        },
        total: u32::try_from(open.len()).unwrap_or(u32::MAX),
        truncated: open.len() > SUMMARY_MAX,
    })
}

/// The serialised word of an enum such as the session state.
fn word(value: &impl Serialize) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|word| word.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// `GET /subject/<decision id>`: the exact bytes of `question.json`, which a
/// consent's digest covers, and the record's state.
fn subject(state: &ConsoleState, id: &str) -> Result<serde_json::Value, Error> {
    if !valid_record_id(id) {
        return Err(Error::invalid_input("a decision id is `d` and a ULID"));
    }
    let record = open_or_not(state, id)?;
    let run = RunDir::open(&state.config.common_dir, false)
        .map_err(|error| Error::unavailable(error.to_string()))?;
    let bytes = run
        .read(&["queue", id], "question.json", MAX_RECORD_BYTES)
        .map_err(|error| Error::unavailable(error.to_string()))?;
    Ok(serde_json::json!({
        "schema_version": SCHEMA_VERSION,
        "id": id,
        "state": record.state.as_str(),
        "question": BASE64_URL_SAFE_NO_PAD.encode(bytes),
    }))
}

/// The folded record `id`, or `not_found`.
fn open_or_not(state: &ConsoleState, id: &str) -> Result<Folded, Error> {
    let records = store::read_all(&state.config.common_dir)
        .map_err(|error| Error::unavailable(error.to_string()))?;
    fold::fold_all(&records, &fold::now())
        .map_err(|error| Error::unavailable(error.to_string()))?
        .into_iter()
        .find(|record| record.question.id == id)
        .ok_or_else(|| Error::not_found("no such decision"))
}

// --- relayed reads -------------------------------------------------------------

/// `GET /c/<path>` and `GET /c/ws/v1`: the console's relayed surface, which
/// serves its views, files, assets and socket with no cookie and acks socket
/// input `policy`. The bearer is checked before this runs; the request is
/// handed on with the `/gate/v1/c` prefix removed.
async fn relay(state: &Arc<ConsoleState>, mut request: Request, rest: &str) -> Response {
    let target = request
        .uri()
        .query()
        .map_or_else(|| format!("/{rest}"), |query| format!("/{rest}?{query}"));
    let Ok(uri) = target.parse::<Uri>() else {
        return failure(Error::not_found("no such relayed route"));
    };
    *request.uri_mut() = uri;
    Handler::call(any_service(http::relayed(Arc::clone(state))), request, ()).await
}

/// The upgrade of `c/ws/v1` must carry the daemon's `Origin` for this port
/// (0030 C-3082), which the relayed router does not check.
fn origin_ok(state: &ConsoleState, request: &Request) -> bool {
    let expected = format!("http://127.0.0.1:{}", state.port());
    request
        .headers()
        .get(ORIGIN)
        .and_then(|value| value.to_str().ok())
        == Some(expected.as_str())
}

// --- consent -------------------------------------------------------------------

/// `POST /consent`: answers `policy` in read-only mode, else hands the body to
/// the consent receipt, whose verdict is the answer.
async fn consent_post(state: &Arc<ConsoleState>, link: Arc<Link>, request: Request) -> Response {
    if state.config.read_only {
        return failure(Error::policy("the console is read-only"));
    }
    let body = match bounded(request).await {
        Ok(body) => body,
        Err(response) => return response,
    };
    let state = Arc::clone(state);
    blocking(move || {
        consent::receive(&state, &link, &body).map(|verdict| Json(verdict).into_response())
    })
    .await
}

#[cfg(test)]
mod tests {
    use crate::console::Config;
    use crate::queue::types::{Blocks, Kind, Question, QuestionOption};

    use super::*;

    /// `adr_0036` C-3606: the bound client names the console's loop; the others' records are left out.
    #[test]
    fn the_open_decisions_leave_out_other_live_loops() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        assert!(crate::git::run(root, &["init", "-q"]).success());
        let common = root.join(".git");
        std::fs::create_dir_all(common.join("hex")).expect("mkdir");
        std::fs::write(
            common.join("hex/goal-session.json"),
            r#"{"v":1,"state":"running","session_id":"s-a","goal_file":"a.md"}"#,
        )
        .expect("a");
        let linked = common.join("worktrees/w");
        std::fs::create_dir_all(linked.join("hex")).expect("mkdir");
        std::fs::write(
            linked.join("gitdir"),
            root.join(".git").display().to_string(),
        )
        .expect("gitdir");
        std::fs::write(
            linked.join("hex/goal-session.json"),
            r#"{"v":1,"state":"running","session_id":"s-b","goal_file":"b.md"}"#,
        )
        .expect("b");
        let run = RunDir::open(&common, true).expect("run dir");
        let option = |key: &str| QuestionOption {
            key: key.to_owned(),
            label: key.to_owned(),
            consequence: "wins".to_owned(),
            value: None,
        };
        for goal in ["a.md", "b.md"] {
            let id = crate::ulid::record_id();
            let question = Question {
                schema_version: crate::queue::types::SCHEMA_VERSION,
                id: id.clone(),
                kind: Kind::Decision,
                artifact: None,
                goal: goal.to_owned(),
                raised_by: "meta".to_owned(),
                branch: "main".to_owned(),
                worktree: ".".to_owned(),
                created: "2026-12-01T00:00:00Z".to_owned(),
                expires_at: "2026-12-08T00:00:00Z".to_owned(),
                question: "Which way?".to_owned(),
                options: vec![option("a"), option("b")],
                recommended: "a".to_owned(),
                rationale: "Cheaper.".to_owned(),
                blocks: Blocks::default(),
                acts: Vec::new(),
                supersedes: None,
                caused_by: None,
                class: Class::OneWay,
                class_reasons: Vec::new(),
                doors_sha: None,
                source: None,
                source_rev: None,
            };
            let bytes = question.encode().expect("question");
            run.publish(&["queue", &id], "question.json", &bytes)
                .expect("record");
        }
        let state = ConsoleState::new(Config::new(root, &common));
        state.session.set_session("s-a", true);
        let open = open_decisions(&state).expect("open");
        let goals: Vec<&str> = open.iter().map(|r| r.question.goal.as_str()).collect();
        assert_eq!(goals, ["a.md"]);
    }
}
