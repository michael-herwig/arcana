//! The consent receipt: verifies a signed envelope against its bindings, the
//! audit log and the open record, then answers the decision with credential
//! `signed`.

use std::sync::{Mutex, PoisonError};

use sha2::{Digest, Sha256};

use super::heads;
use super::input::Link;
use crate::console::ConsoleState;
use crate::console::error::Error;
use crate::console::inbox::NewItem;
use crate::console::model::{Credential, InboxKind};
use crate::gate::envelope::TYPE_CONSENT;
use crate::gate::proto::{
    self, ConsentBody, ConsentOutcome, ConsentRequest, ConsentResponse, Presence,
};
use crate::gate::verify::{Expect, Mode, verify};
use crate::queue::answer::{AnswerError, AnswerInput, TrustFiles, answer_in};
use crate::queue::fold;
use crate::queue::store::{self, Stored};
use crate::queue::types::{
    Credential as AnswerCredential, MAX_RECORD_BYTES, Origin, Signature, State, Surface,
};
use crate::rundir::RunDir;
use crate::ulid::valid_record_id;

/// One receipt runs at a time: two for one record never interleave their
/// store and answer, and the heads file is never written by two at once.
static RECEIPTS: Mutex<()> = Mutex::new(());

/// Why a receipt stopped: a check refused the envelope, or a store failed.
pub(super) enum Stop {
    /// The slug of the check that refused it.
    Refused(&'static str),
    /// The session could not look: the daemon may try again.
    Fault(Error),
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        Self::Fault(error)
    }
}

fn fault(error: impl std::fmt::Display) -> Stop {
    Stop::Fault(Error::unavailable(error.to_string()))
}

/// Receives one consent envelope; a check that refuses it is an `Ok` answer
/// with outcome `refused` and the check's slug. Blocking: the stores read and
/// write files.
///
/// # Errors
/// `unavailable` when the session has no id yet or a store, the audit log or
/// the heads file cannot be read or written.
pub fn receive(state: &ConsoleState, link: &Link, body: &[u8]) -> Result<ConsentResponse, Error> {
    let Some(session_id) = state.session.snapshot().session_id else {
        return Err(Error::unavailable("the session is not bound yet"));
    };
    let _serial = RECEIPTS.lock().unwrap_or_else(PoisonError::into_inner);
    match admit(state, link, &session_id, body) {
        Ok(()) => Ok(ConsentResponse {
            outcome: ConsentOutcome::Applied,
            reason: None,
        }),
        Err(Stop::Refused(slug)) => Ok(ConsentResponse {
            outcome: ConsentOutcome::Refused,
            reason: Some(slug.to_owned()),
        }),
        Err(Stop::Fault(error)) => Err(error),
    }
}

/// The checks of the receipt in their order, then the envelope is stored and
/// the decision answered.
fn admit(state: &ConsoleState, link: &Link, session_id: &str, body: &[u8]) -> Result<(), Stop> {
    let request: ConsentRequest =
        proto::from_slice(body).map_err(|_| Stop::Refused("malformed"))?;
    let envelope = request.envelope.as_bytes();
    let expect = Expect {
        payload_type: TYPE_CONSENT,
        server_id: Some(&state.config.server_id),
        epoch: Some(&state.config.epoch),
        session_id: Some(session_id),
        now: link.now_secs(),
        mode: Mode::Live,
    };
    let (verified, files, log_dir) = link.with_watch(|watch| {
        let (trust, pin) = watch
            .check(link.instant())
            .map_err(|error| Stop::Refused(error.slug()))?;
        let verified =
            verify(envelope, trust, pin, &expect).map_err(|error| Stop::Refused(error.slug()))?;
        let (trust_path, pin_path) = watch.paths();
        let log_dir = trust_path.parent().map(std::path::Path::to_path_buf);
        let files = TrustFiles::new(trust_path.to_path_buf(), pin_path.to_path_buf());
        Ok::<_, Stop>((verified, files, log_dir))
    })?;
    let claims: ConsentBody =
        proto::from_slice(verified.payload()).map_err(|_| Stop::Refused("malformed"))?;
    if claims.presence == Presence::Uv {
        return Err(Stop::Refused("unsupported_version"));
    }

    let common = &state.config.common_dir;
    let id = claims.decision_id.as_str();
    let queue = store::read_queue_with(common, Some(&files))
        .map_err(fault)?
        .unwrap_or_default();
    let stored = queue
        .records
        .iter()
        .find(|stored| stored.question.id == id)
        .filter(|_| valid_record_id(id))
        .ok_or(Stop::Refused("binding_mismatch"))?;
    if !link.first_sight(&claims.nonce) {
        return Err(Stop::Refused("replay"));
    }
    check_note(&claims, request.note.as_deref())?;
    let question = question_bytes(state, id)?;
    if !claims
        .subject_sha256
        .eq_ignore_ascii_case(&sha256_hex(&question))
    {
        return Err(Stop::Refused("stale"));
    }
    check_open(stored, &queue.records)?;

    let envelope_sha256 = sha256_hex(envelope);
    let log_dir = log_dir.ok_or_else(|| fault("the trust file has no directory"))?;
    heads::check(state, &log_dir, &claims, &envelope_sha256)?;
    let item = claims.record_id.as_str();
    state.inbox.check_room(item)?;

    // The envelope lands before the answer, so a signed answer never exists
    // without it; a crash between the two leaves an envelope the next receipt
    // replaces.
    RunDir::open(common, true)
        .and_then(|run| run.replace(&["consent"], &format!("{id}.json"), envelope))
        .map_err(fault)?;
    let input = AnswerInput {
        option: claims.option.clone(),
        note: request.note.clone(),
        credential: AnswerCredential::Signed,
        quote: None,
        signature: Some(Signature {
            payload_type: TYPE_CONSENT.to_owned(),
            kid: claims.kid.clone(),
            record_id: id.to_owned(),
            envelope_sha256,
        }),
        origin: Origin {
            surface: Surface::Gate,
            server_id: Some(state.config.server_id.clone()),
            epoch: Some(state.config.epoch.clone()),
        },
    };
    match answer_in(common, id, &input, &files) {
        Ok(_) => {}
        Err(AnswerError::Refused { .. } | AnswerError::NotWitnessed(_)) => {
            return Err(Stop::Refused("answer_refused"));
        }
        Err(AnswerError::Store(error)) => return Err(fault(error)),
    }
    // The decision is answered: a missing inbox item never turns the receipt into a fault.
    announce(state, stored, &claims, request.note.as_deref());
    Ok(())
}

/// The note the request carries is the one the envelope hashed.
fn check_note(claims: &ConsentBody, note: Option<&str>) -> Result<(), Stop> {
    let held = note.map(|note| sha256_hex(note.as_bytes()));
    let same = match (&claims.note_sha256, &held) {
        (None, None) => true,
        (Some(signed), Some(held)) => signed.eq_ignore_ascii_case(held),
        _ => false,
    };
    if same {
        Ok(())
    } else {
        Err(Stop::Refused("note_mismatch"))
    }
}

/// The record is `parked` or `assumed` and holds no answer that counts. An
/// answer that counts, whoever wrote it, makes this envelope a second one; one
/// the fold ignores (its key or witness is gone) leaves the record open, and
/// the queue keeps it beside the fresh answer.
fn check_open(stored: &Stored, records: &[Stored]) -> Result<(), Stop> {
    let folded = fold::fold_all(records, &fold::now()).map_err(fault)?;
    let Some(view) = folded
        .iter()
        .find(|view| view.question.id == stored.question.id)
    else {
        return Err(Stop::Refused("not_open"));
    };
    if view.answer.is_some() {
        return Err(Stop::Refused("replay"));
    }
    if matches!(view.state, State::Parked | State::Assumed) {
        Ok(())
    } else {
        Err(Stop::Refused("not_open"))
    }
}

/// The exact bytes of the record's `question.json`, which the subject hash covers.
fn question_bytes(state: &ConsoleState, id: &str) -> Result<Vec<u8>, Stop> {
    RunDir::open(&state.config.common_dir, false)
        .and_then(|run| run.read(&["queue", id], "question.json", MAX_RECORD_BYTES))
        .map_err(fault)
}

/// Tells the agent: an inbox item with credential `signed`, named by the
/// consent record, which M4's frame renders. A failure is logged, not returned:
/// the agent finds the answer with `hex queue show`.
fn announce(state: &ConsoleState, stored: &Stored, claims: &ConsentBody, note: Option<&str>) {
    let body = note.map_or_else(
        || claims.option.clone(),
        |note| format!("{}\n{note}", claims.option),
    );
    let created = state.inbox.create(NewItem {
        id: claims.record_id.clone(),
        kind: InboxKind::DecisionAnswer,
        record: stored.question.goal.clone(),
        anchor_id: None,
        thread: None,
        control: None,
        values: None,
        decision: Some(claims.decision_id.clone()),
        class: Some(stored.question.class.as_str().to_owned()),
        proposal: None,
        body,
        credential: Credential::Signed,
    });
    if let Err(error) = created {
        tracing::warn!(
            error = %error.message,
            decision = %claims.decision_id,
            "the answer is stored but its inbox item is not"
        );
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |text, byte| format!("{text}{byte:02x}"))
}
