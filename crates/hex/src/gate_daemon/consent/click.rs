//! `POST /api/v1/consent`: the checks of a click, the signature and the
//! delivery.

use std::path::Path as FsPath;
use std::sync::Arc;
use std::time::SystemTime;

use crate::gate::envelope::TYPE_CONSENT;
use crate::gate::proto::{
    AuditPos, ConsentBody, ConsentOutcome, ConsentRequest, ConsentResponse, Delivery, Presence, Raw,
};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use base64::Engine as _;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as B64;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::Consent;
use super::nonces::Refusal;
use super::reply::{error, internal, invalid, unauthorized, verdict};
use super::subject::{self, Failure, Subject};
use crate::gate_daemon::state::{AuditLog as _, HandleError};

const ROUTE: &str = "/api/v1/consent";
/// A signed consent is valid this many seconds.
const VALIDITY: u64 = 60;
const MAX_NOTE_CHARS: usize = 2_000;
const MAX_REASON: usize = 32;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Device {
    nonce: String,
    sig: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Click {
    display_nonce: String,
    option: String,
    #[serde(default)]
    note: Option<String>,
    device: Device,
}

/// Who a refusal is logged against.
struct Who<'a> {
    pairing: &'a str,
    decision: Option<&'a str>,
}

pub(super) async fn consent(
    State(consent): State<Arc<Consent>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !consent.on_gate(&headers) {
        return error(
            StatusCode::FORBIDDEN,
            "policy",
            "consent is taken on the gate origin only",
        );
    }
    let Some(pairing) = consent.browsers.authenticate(&headers) else {
        return unauthorized();
    };
    let click: Click = match crate::gate::proto::from_slice(&body) {
        Ok(click) => click,
        Err(_) => {
            return invalid("the body needs display_nonce, option, device and at most a note");
        }
    };
    if click
        .note
        .as_ref()
        .is_some_and(|note| note.chars().count() > MAX_NOTE_CHARS)
    {
        return invalid("the note is too long");
    }
    let shown = match consent.admit(&pairing, &click).await {
        Ok(shown) => shown,
        Err(refusal) => return refusal,
    };
    let who = Who {
        pairing: &pairing,
        decision: Some(&shown.decision),
    };

    // 3. The record as the session serves it now.
    let Some(client) = consent.sessions.client(&shown.server_id) else {
        return unavailable();
    };
    let subject = match subject::fetch(&client, &shown.decision).await {
        Ok(subject) => subject,
        Err(Failure::Unavailable) => return unavailable(),
        Err(Failure::Gone) => {
            return consent.refuse(&who, "not_open", StatusCode::CONFLICT).await;
        }
        Err(Failure::Unshowable(_)) => {
            return consent
                .refuse(&who, "unshowable", StatusCode::UNPROCESSABLE_ENTITY)
                .await;
        }
    };
    if !subject.is_open() {
        return consent.refuse(&who, "not_open", StatusCode::CONFLICT).await;
    }
    if subject.sha256 != shown.subject_sha256 {
        return consent.refuse(&who, "stale", StatusCode::CONFLICT).await;
    }

    // 4. The option, among the record's own.
    if !subject
        .question
        .options
        .iter()
        .any(|option| option.key == click.option)
    {
        return consent
            .refuse(&who, "unknown_option", StatusCode::BAD_REQUEST)
            .await;
    }

    let facts = Facts {
        click: &click,
        shown: &shown,
        subject: &subject,
        pairing: &pairing,
        origin: origin_of(&headers),
        client,
    };
    consent.sign_and_deliver(facts).await
}

/// The daemon origin that served the view: the request's own.
fn origin_of(headers: &HeaderMap) -> String {
    let text = |name| headers.get(name).and_then(|value| value.to_str().ok());
    text(axum::http::header::ORIGIN)
        .map(str::to_owned)
        .or_else(|| text(axum::http::header::HOST).map(|host| format!("http://{host}")))
        .unwrap_or_default()
}

/// Everything a signed consent is made of.
struct Facts<'a> {
    click: &'a Click,
    shown: &'a super::nonces::Shown,
    subject: &'a Subject,
    pairing: &'a str,
    origin: String,
    client: crate::gate_daemon::control::SessionClient,
}

fn unavailable() -> Response {
    verdict(StatusCode::BAD_GATEWAY, "unavailable", None)
}

impl Consent {
    /// Logs a `refused` entry and answers the refusal.
    async fn refuse(&self, who: &Who<'_>, reason: &str, status: StatusCode) -> Response {
        let mut fields = json!({"route": ROUTE, "reason": reason, "pairing": who.pairing});
        if let (Some(decision), Value::Object(map)) = (who.decision, &mut fields) {
            map.insert("decision_id".to_owned(), json!(decision));
        }
        if self.append("refused", fields).await.is_err() {
            return internal("the refusal could not be logged");
        }
        verdict(status, "refused", Some(reason))
    }

    /// Appends an audit line off the async threads: the log syncs a file.
    async fn append(&self, event: &'static str, fields: Value) -> Result<(), HandleError> {
        let log = Arc::clone(&self.log);
        tokio::task::spawn_blocking(move || log.append(event, fields).map(|_| ()))
            .await
            .map_err(|error| HandleError(error.to_string()))?
    }

    /// Checks 1 and 2 of a click: the device proof, then the display nonce.
    async fn admit(&self, pairing: &str, click: &Click) -> Result<super::nonces::Shown, Response> {
        let note_sha = click.note.as_ref().map(|note| sha256_hex(note.as_bytes()));
        let binding = format!(
            "{}\n{}\n{}",
            click.display_nonce,
            click.option,
            note_sha.as_deref().unwrap_or("")
        );
        let known = self
            .nonces()
            .peek(&click.display_nonce, pairing)
            .map(|shown| shown.decision.clone());
        let who = Who {
            pairing,
            decision: known.as_deref(),
        };
        let proof = self.browsers.verify_proof(
            pairing,
            "consent",
            &binding,
            &click.device.nonce,
            &click.device.sig,
        );
        if proof.is_err() {
            return Err(self
                .refuse(&who, "device_proof", StatusCode::FORBIDDEN)
                .await);
        }
        let now = self.clock.now();
        let taken = self.nonces().take(&click.display_nonce, pairing, now);
        match taken {
            Ok(shown) => Ok(shown),
            Err(Refusal::Unknown) => Err(self
                .refuse(&who, "display_nonce", StatusCode::FORBIDDEN)
                .await),
            Err(Refusal::TooEarly) => {
                Err(self.refuse(&who, "too_early", StatusCode::FORBIDDEN).await)
            }
        }
    }

    /// The body of the consent: the session's own bytes' hash, the record's
    /// facts and the click's choice. `audit` is filled under the log's lock.
    fn body(facts: &Facts<'_>, kid: String, session_id: String) -> Option<ConsentBody> {
        let question = &facts.subject.question;
        let iat = unix_seconds();
        Some(ConsentBody {
            v: 1,
            kid,
            record_id: format!("c{}", crate::ulid::next()),
            decision_id: facts.shown.decision.clone(),
            subject_sha256: facts.subject.sha256.clone(),
            option: facts.click.option.clone(),
            note_sha256: facts
                .click
                .note
                .as_ref()
                .map(|note| sha256_hex(note.as_bytes())),
            session_id,
            server_id: facts.shown.server_id.clone(),
            epoch: facts.client.epoch().to_owned(),
            repo_id: repo_id(&question.worktree),
            worktree: question.worktree.clone(),
            branch: question.branch.clone(),
            pairing: facts.pairing.to_owned(),
            origin: facts.origin.clone(),
            presence: Presence::Click,
            shown_at: facts.shown.unix,
            iat,
            exp: iat + VALIDITY,
            nonce: nonce().ok()?,
            audit: AuditPos {
                seq: 0,
                prev: String::new(),
            },
        })
    }

    async fn sign_and_deliver(&self, facts: Facts<'_>) -> Response {
        let Some(kid) = self.state.signer.kid() else {
            return unavailable();
        };
        let Some(session_id) = self.sessions.session_id(&facts.shown.server_id) else {
            return unavailable();
        };
        let Some(body) = Self::body(&facts, kid, session_id) else {
            return internal("no random bytes");
        };
        let dwell_ms = u64::try_from(
            self.clock
                .now()
                .saturating_duration_since(facts.shown.at)
                .as_millis(),
        )
        .unwrap_or(u64::MAX);
        let record_id = body.record_id.clone();
        let fields = json!({
            "record_id": record_id,
            "decision_id": body.decision_id,
            "server_id": body.server_id,
            "subject_sha256": body.subject_sha256,
            "option": body.option,
            "pairing": body.pairing,
            "nonce": body.nonce,
            "dwell_ms": dwell_ms,
            "outcome": "signed",
        });
        let log = Arc::clone(&self.log);
        let signed = tokio::task::spawn_blocking(move || {
            log.sign_and_append(
                TYPE_CONSENT,
                |seq, prev| {
                    let mut body = body;
                    body.audit = AuditPos {
                        seq,
                        prev: prev.to_owned(),
                    };
                    serde_json::to_value(&body).unwrap_or(Value::Null)
                },
                "consent",
                fields,
            )
        })
        .await;
        let Ok(Ok((envelope, _))) = signed else {
            return unavailable();
        };

        let sent = std::str::from_utf8(&envelope)
            .ok()
            .and_then(|text| Raw::from_json(text).ok())
            .and_then(|envelope| {
                serde_json::to_vec(&ConsentRequest {
                    envelope,
                    note: facts.click.note.clone(),
                })
                .ok()
            });
        let (delivery, reason) = match sent {
            Some(request) => match facts.client.post("/consent", request).await {
                Ok(answer) => settle(answer.status, &answer.body),
                Err(_) => (Delivery::Unavailable, None),
            },
            None => (Delivery::Unavailable, None),
        };
        let mut done = json!({
            "ref": record_id,
            "server_id": facts.shown.server_id,
            "outcome": delivery,
        });
        if let (Some(reason), Value::Object(map)) = (&reason, &mut done) {
            map.insert("reason".to_owned(), json!(reason));
        }
        if self.append("delivered", done).await.is_err() {
            return internal("the delivery could not be logged");
        }
        match delivery {
            Delivery::Applied => verdict(StatusCode::OK, "applied", None),
            Delivery::Refused => verdict(StatusCode::OK, "refused", reason.as_deref()),
            Delivery::Unavailable => unavailable(),
        }
    }
}

/// What the session's answer to a delivered consent comes to.
fn settle(status: u16, body: &[u8]) -> (Delivery, Option<String>) {
    if status == 200 {
        return match crate::gate::proto::from_slice::<ConsentResponse>(body) {
            Ok(answer) if answer.outcome == ConsentOutcome::Applied => (Delivery::Applied, None),
            Ok(answer) => (
                Delivery::Refused,
                Some(slug(answer.reason.as_deref().unwrap_or("refused"))),
            ),
            Err(_) => (Delivery::Unavailable, None),
        };
    }
    let class = serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|value| {
            value
                .pointer("/error/class")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_default();
    match class.as_str() {
        "" | "unavailable" | "timeout" | "internal" => (Delivery::Unavailable, None),
        other if (400..500).contains(&status) => (Delivery::Refused, Some(slug(other))),
        _ => (Delivery::Unavailable, None),
    }
}

/// A reason from the session, cut to the slug alphabet so nothing it says
/// reaches the log or the page beyond a short word.
fn slug(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
        .take(MAX_REASON)
        .collect();
    if cleaned.is_empty() {
        "refused".to_owned()
    } else {
        cleaned
    }
}

fn nonce() -> Result<String, getrandom::Error> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes)?;
    Ok(B64.encode(bytes))
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut text, byte| {
            // Writing to a `String` cannot fail.
            let _ = write!(text, "{byte:02x}");
            text
        })
}

/// SHA-256 hex of the git common dir of `worktree`.
///
/// shortcut: the registration's `common_dir` is not kept by the session
/// table, so this reads it from the worktree on disk and falls back to the
/// worktree's own `.git` path; keep `common_dir` in the table and use it.
fn repo_id(worktree: &str) -> String {
    let dot_git = FsPath::new(worktree).join(".git");
    let common = std::fs::read_to_string(&dot_git)
        .ok()
        .and_then(|text| {
            let gitdir = FsPath::new(text.strip_prefix("gitdir:")?.trim()).to_path_buf();
            let gitdir = if gitdir.is_absolute() {
                gitdir
            } else {
                FsPath::new(worktree).join(gitdir)
            };
            let relative = std::fs::read_to_string(gitdir.join("commondir")).ok()?;
            Some(gitdir.join(relative.trim()))
        })
        .unwrap_or(dot_git);
    let real = std::fs::canonicalize(&common).unwrap_or(common);
    sha256_hex(real.to_string_lossy().as_bytes())
}
