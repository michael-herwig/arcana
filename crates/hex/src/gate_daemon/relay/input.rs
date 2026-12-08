//! The daemon's half of an input receipt: one signed envelope per input
//! action, logged before it leaves and again with what became of it, and the
//! ack the browser gets back.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::gate::envelope::TYPE_INPUT;
use crate::gate::proto::{
    DeliveredEntry, Delivery, InputAction, InputBody, InputRequest, Raw, RelayEntry, SessionState,
    SignedOutcome,
};
use base64::Engine as _;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as B64;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{Grant, Relay};
use crate::gate_daemon::control::{ClientError, SessionClient};
use crate::gate_daemon::state::HandleError;

/// How long a signed input stays valid, in seconds.
const VALIDITY: u64 = 60;

/// The longest a refusal's reason is kept in the audit log.
const REASON_BYTES: usize = 120;

/// The action of one input frame.
pub(super) struct Action {
    pub(super) id: String,
    pub(super) kind: String,
    pub(super) data: Raw,
}

/// What the session said to the post.
enum Verdict {
    /// The session applied the action; `outcome` and `data` are its own.
    Applied {
        outcome: String,
        data: Option<Value>,
    },
    /// The session refused it, with its error object.
    Refused { error: Value, outcome: String },
    /// An answer that is neither an ack nor an error object.
    Garbled,
}

/// An input signed and logged, ready to post.
struct Prepared {
    client: SessionClient,
    request: Vec<u8>,
}

/// Why an input was not signed or logged: the error class and its message.
type Refusal = (&'static str, &'static str);

impl Relay {
    /// Signs `action` for the session `label`, posts it and returns the ack
    /// frame text for the browser. Nothing is signed or logged for a session
    /// that cannot take input, and the `relay` entry is written before the
    /// post leaves.
    pub(super) async fn deliver(&self, label: &str, grant: &Grant, action: Action) -> String {
        let prepared = match self.prepare(label, grant, &action).await {
            Ok(prepared) => prepared,
            Err((class, message)) => {
                let error = Some(problem(class, message));
                return ack(&action.id, false, "not_applied", error, None);
            }
        };
        let Prepared { client, request } = prepared;
        let answer =
            tokio::time::timeout(self.settings.timeout, client.post("/input", request)).await;
        let (frame, delivery, reason) = match answer {
            Ok(Ok(answer)) => settle(&action.id, &answer.body),
            Ok(Err(failure)) => unreached(&action.id, failure),
            Err(_) => unreached(&action.id, ClientError::Timeout),
        };
        let done = DeliveredEntry {
            reference: action.id,
            server_id: client.server_id().to_owned(),
            outcome: delivery,
            reason,
        };
        match serde_json::to_value(&done) {
            Ok(fields) => {
                if let Err(error) = self.log("delivered", fields).await {
                    tracing::error!(%error, "a delivery was not logged");
                }
            }
            Err(error) => tracing::error!(%error, "a delivery was not logged"),
        }
        frame
    }

    /// Checks the session can take input, signs the envelope, frames the
    /// post and writes the `relay` entry that must precede it.
    async fn prepare(
        &self,
        label: &str,
        grant: &Grant,
        action: &Action,
    ) -> Result<Prepared, Refusal> {
        let session_id = self
            .sessions
            .session_id(label)
            .ok_or(("conflict", "the session is not bound yet"))?;
        match self.sessions.state_of(label) {
            Some(SessionState::Live) => {}
            Some(_) => return Err(("conflict", "the session cannot take input")),
            None => return Err(("unavailable", "the session is gone")),
        }
        let client = self
            .sessions
            .client(label)
            .ok_or(("unavailable", "the session is gone"))?;
        let kid = self
            .state
            .signer
            .kid()
            .ok_or(("unavailable", "the gate has no signing key"))?;
        let nonce = nonce().map_err(|_| ("internal", "no random bytes"))?;
        let iat = unix_seconds();
        let body = InputBody {
            v: 1,
            kid,
            server_id: client.server_id().to_owned(),
            epoch: client.epoch().to_owned(),
            session_id,
            action_id: action.id.clone(),
            action_kind: action.kind.clone(),
            data_sha256: sha256_hex(action.data.as_bytes()),
            pairing: grant.pairing.clone(),
            nonce,
            iat,
            exp: iat + VALIDITY,
        };
        let envelope = serde_json::to_vec(&body)
            .map_err(|error| HandleError(error.to_string()))
            .and_then(|bytes| self.state.signer.sign(TYPE_INPUT, &bytes))
            .map_err(|_| ("unavailable", "the input could not be signed"))?;
        let framed = std::str::from_utf8(&envelope)
            .ok()
            .and_then(|text| Raw::from_json(text).ok())
            .and_then(|envelope| {
                serde_json::to_vec(&InputRequest {
                    envelope,
                    action: InputAction {
                        id: action.id.clone(),
                        kind: action.kind.clone(),
                        data: action.data.clone(),
                    },
                })
                .ok()
            })
            .ok_or(("internal", "the input could not be framed"))?;
        let entry = RelayEntry {
            server_id: body.server_id,
            session_id: body.session_id,
            pairing: body.pairing,
            action_kind: body.action_kind,
            action_id: body.action_id,
            data_sha256: body.data_sha256,
            nonce: body.nonce,
            envelope_sha256: sha256_hex(&envelope),
            outcome: SignedOutcome::Signed,
        };
        let fields = serde_json::to_value(&entry)
            .map_err(|_| ("internal", "the input could not be logged"))?;
        self.log("relay", fields)
            .await
            .map_err(|_| ("unavailable", "the input could not be logged"))?;
        Ok(Prepared {
            client,
            request: framed,
        })
    }

    /// Appends an audit entry off the async threads: the log syncs a file.
    async fn log(&self, event: &'static str, fields: Value) -> Result<(), HandleError> {
        let audit = std::sync::Arc::clone(&self.state.audit);
        tokio::task::spawn_blocking(move || audit.append(event, fields).map(|_| ()))
            .await
            .map_err(|error| HandleError(error.to_string()))?
    }
}

/// The ack, the delivery and the refusal's reason for what the session
/// answered.
fn settle(re: &str, body: &[u8]) -> (String, Delivery, Option<String>) {
    match read_answer(body) {
        Verdict::Applied { outcome, data } => {
            (ack(re, true, &outcome, None, data), Delivery::Applied, None)
        }
        Verdict::Refused { error, outcome } => {
            let text = |field: &str| error.get(field).and_then(Value::as_str);
            let delivery = if matches!(text("class"), Some("unavailable" | "timeout" | "internal"))
            {
                Delivery::Unavailable
            } else {
                Delivery::Refused
            };
            let reason = text("message").map(clip);
            (
                ack(re, false, &outcome, Some(error), None),
                delivery,
                reason,
            )
        }
        Verdict::Garbled => (
            ack(
                re,
                false,
                "unknown",
                Some(problem(
                    "unavailable",
                    "the session's answer was not understood",
                )),
                None,
            ),
            Delivery::Unavailable,
            Some("garbled".to_owned()),
        ),
    }
}

/// What the browser and the log are told when the post got no answer.
fn unreached(re: &str, failure: ClientError) -> (String, Delivery, Option<String>) {
    let (class, outcome) = match failure {
        ClientError::Timeout => ("timeout", "unknown"),
        ClientError::Identity | ClientError::BadPath | ClientError::Entropy => {
            ("unavailable", "not_applied")
        }
        ClientError::Unreachable | ClientError::BadResponse => ("unavailable", "unknown"),
    };
    (
        ack(
            re,
            false,
            outcome,
            Some(problem(class, "the session did not take the input")),
            None,
        ),
        Delivery::Unavailable,
        Some(class.to_owned()),
    )
}

/// The session's answer to a post: an ack, or the error object of a refusal.
fn read_answer(body: &[u8]) -> Verdict {
    let Ok(Value::Object(answer)) = serde_json::from_slice::<Value>(body) else {
        return Verdict::Garbled;
    };
    let outcome = |default: &str| {
        answer
            .get("outcome")
            .and_then(Value::as_str)
            .map_or_else(|| default.to_owned(), str::to_owned)
    };
    if answer.get("type").and_then(Value::as_str) == Some("ack") {
        return match answer.get("ok").and_then(Value::as_bool) {
            Some(true) => Verdict::Applied {
                outcome: outcome("applied"),
                data: answer.get("data").cloned(),
            },
            Some(false) => Verdict::Refused {
                error: answer
                    .get("error")
                    .filter(|error| error.is_object())
                    .cloned()
                    .unwrap_or_else(|| problem("policy", "the session refused the input")),
                outcome: outcome("not_applied"),
            },
            None => Verdict::Garbled,
        };
    }
    match answer.get("error") {
        Some(error) if error.is_object() => Verdict::Refused {
            error: error.clone(),
            outcome: "not_applied".to_owned(),
        },
        _ => Verdict::Garbled,
    }
}

/// An ack frame: `{schema_version, type: "ack", re, ok, outcome, error?, data?}`.
fn ack(re: &str, ok: bool, outcome: &str, error: Option<Value>, data: Option<Value>) -> String {
    let mut frame = Map::new();
    frame.insert("schema_version".to_owned(), json!(1));
    frame.insert("type".to_owned(), json!("ack"));
    frame.insert("re".to_owned(), json!(re));
    frame.insert("ok".to_owned(), json!(ok));
    frame.insert("outcome".to_owned(), json!(outcome));
    if let Some(error) = error {
        frame.insert("error".to_owned(), error);
    }
    if let Some(data) = data {
        frame.insert("data".to_owned(), data);
    }
    Value::Object(frame).to_string()
}

/// An error object of the console's wire.
fn problem(class: &str, message: &str) -> Value {
    json!({
        "class": class,
        "retryable": matches!(class, "unavailable" | "timeout"),
        "message": message,
    })
}

fn clip(text: &str) -> String {
    text.chars().take(REASON_BYTES).collect()
}

fn nonce() -> Result<String, getrandom::Error> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes)?;
    Ok(B64.encode(bytes))
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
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
