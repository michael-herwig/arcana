//! The one function that writes `answer.json` or a `proposal` event.

use std::fmt;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::fold;
use super::session;
use super::store::{self, StoreError, Stored};
use super::types::{
    Answer, Class, Credential, Event, EventKind, Folded, MAX_RECORD_BYTES, Origin, Question,
    SCHEMA_VERSION, Signature, State, Surface,
};
use crate::console::activity::witness::{KEEP, is_machine_turn};
use crate::console::paths;
use crate::gate::envelope::TYPE_CONSENT;
use crate::gate::proto::{self, ConsentBody, Presence};
use crate::gate::trust;
use crate::gate::verify::{Expect, Mode, verify};
use crate::paths as user_paths;
use crate::report::Refusal;
use crate::rundir::{RunDir, RunDirError};

/// The most bytes of a stored consent envelope the function reads.
const MAX_ENVELOPE_BYTES: usize = 64 * 1024;

/// The most bytes of one witness file the check reads: a turn keeps 4,000
/// characters, which JSON escaping can grow to six bytes each.
const MAX_WITNESS_BYTES: u64 = 256 * 1024;

/// The most bytes of a session transcript the corroboration reads.
const MAX_TRANSCRIPT_BYTES: u64 = 32 * 1024 * 1024;

/// The most `link` proposals one record keeps: each is an event, and a record
/// holds at most 256.
const MAX_PROPOSALS: usize = 8;

/// What an answering surface hands the function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerInput {
    /// The option key chosen.
    pub option: String,
    /// A note, at most 2,000 characters.
    pub note: Option<String>,
    /// How the answer arrived.
    pub credential: Credential,
    /// The human's words, for a `typed` answer.
    pub quote: Option<String>,
    /// The consent envelope reference, for a `signed` answer.
    pub signature: Option<Signature>,
    /// Where the answer came from.
    pub origin: Origin,
}

/// What the function did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answered {
    /// The record id.
    pub id: String,
    /// The folded state afterwards.
    pub state: State,
    /// The credential recorded.
    pub credential: Credential,
    /// Whether the transcript held the quote, when it could be read. Advisory:
    /// the transcript is found through the caller's own environment, so it can
    /// differ from the one the human typed into.
    pub corroborated: Option<bool>,
    /// `Some(true)` for a witnessed typed `one_way` answer; `None` where no witness applies.
    pub witnessed: Option<bool>,
    /// True when an equal answer already stood and nothing was written.
    pub noop: bool,
    /// True when a `proposal` event was written instead of an answer.
    pub proposal: bool,
}

/// Checks the envelope a `signed` answer rests on: its reference and the
/// stored envelope bytes. An `Err` refuses the answer.
pub type Verify<'a> = dyn Fn(&Signature, &[u8]) -> Result<(), String> + 'a;

/// Why the function wrote nothing.
#[derive(Debug)]
pub enum AnswerError {
    /// Turns were witnessed after the record was raised, and none holds the quote.
    NotWitnessed(String),
    /// The answer breaks a rule of the record, the credential or the format.
    Refused {
        /// What was refused.
        why: String,
        /// The one thing that fixes it.
        fix: String,
    },
    /// The store failed.
    Store(StoreError),
}

impl fmt::Display for AnswerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotWitnessed(why) | Self::Refused { why, .. } => f.write_str(why),
            Self::Store(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for AnswerError {}

impl From<StoreError> for AnswerError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<fold::FoldError> for AnswerError {
    fn from(error: fold::FoldError) -> Self {
        Self::Store(error.into())
    }
}

impl From<Refusal> for AnswerError {
    fn from(refusal: Refusal) -> Self {
        Self::Refused {
            why: refusal.error,
            fix: refusal.fix,
        }
    }
}

impl From<AnswerError> for Refusal {
    fn from(error: AnswerError) -> Self {
        match error {
            AnswerError::Refused { why, fix } => Self::new(why, fix),
            AnswerError::NotWitnessed(why) => Self::new(
                why,
                "type the answer in the loop's own session, then run it again",
            ),
            AnswerError::Store(error) => error.into(),
        }
    }
}

fn refused<T>(why: impl Into<String>, fix: impl Into<String>) -> Result<T, AnswerError> {
    Err(AnswerError::Refused {
        why: why.into(),
        fix: fix.into(),
    })
}

/// The trust file and the pin a `signed` answer is verified against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustFiles {
    trust: PathBuf,
    pin: PathBuf,
}

impl TrustFiles {
    /// The files at `trust` and `pin`.
    #[must_use]
    pub fn new(trust: PathBuf, pin: PathBuf) -> Self {
        Self { trust, pin }
    }

    /// The gate's files for the current user, or `None` when the platform
    /// names no home directory.
    #[must_use]
    pub fn user() -> Option<Self> {
        let dirs = user_paths::dirs().ok()?;
        Some(Self::new(
            dirs.state().join("trust.json"),
            dirs.config().join("gate-pin.json"),
        ))
    }
}

/// Answers record `id` of the queue under `common_dir`; a `signed` answer is
/// verified against the current user's trust file and pin, and refused when
/// either is absent.
///
/// # Errors
/// As [`answer_in`].
pub fn answer(common_dir: &Path, id: &str, input: &AnswerInput) -> Result<Answered, AnswerError> {
    match TrustFiles::user() {
        Some(files) => answer_in(common_dir, id, input, &files),
        None => answer_with(common_dir, id, input, &|_, _| {
            Err("the user's state directories cannot be resolved".to_owned())
        }),
    }
}

/// [`answer`] with the trust file and the pin given.
///
/// # Errors
/// As [`answer_with`]; a `signed` answer is refused unless [`verify_consent`]
/// accepts its stored envelope.
pub fn answer_in(
    common_dir: &Path,
    id: &str,
    input: &AnswerInput,
    files: &TrustFiles,
) -> Result<Answered, AnswerError> {
    let verify = consent_verifier(common_dir, files, input);
    answer_core(common_dir, id, input, &verify, Some(files))
}

/// The verifier of a `signed` input: [`verify_consent`] bound to the record's
/// `question.json` as it stands under `common_dir` and to the session of that
/// record's own goal.
fn consent_verifier<'a>(
    common_dir: &'a Path,
    files: &'a TrustFiles,
    input: &'a AnswerInput,
) -> impl Fn(&Signature, &[u8]) -> Result<(), String> + 'a {
    move |signature, envelope| {
        let question = question_bytes(common_dir, &signature.record_id)?;
        let goal = Question::decode(&question)
            .map_err(|error| error.to_string())?
            .goal;
        let session_id = goal_session_id(common_dir, &goal);
        verify_consent(
            files,
            &Bound {
                decision: &signature.record_id,
                option: &input.option,
                note: input.note.as_deref(),
                question: &question,
                origin: &input.origin,
                session_id: session_id.as_deref(),
            },
            signature,
            envelope,
        )
    }
}

/// The client session that may answer for `goal`: its own goal session's, never
/// another loop's (`adr_0036` C-3605).
fn goal_session_id(common_dir: &Path, goal: &str) -> Option<String> {
    session::of_goal(common_dir, goal)?.session_id
}

/// What a consent envelope must say, taken from the record and the answer.
#[derive(Debug, Clone, Copy)]
pub struct Bound<'a> {
    /// The record id.
    pub decision: &'a str,
    /// The option key the answer chooses.
    pub option: &'a str,
    /// The note the answer carries.
    pub note: Option<&'a str>,
    /// The exact bytes of the record's `question.json`.
    pub question: &'a [u8],
    /// Where the answer came from; its server and epoch bind the envelope.
    pub origin: &'a Origin,
    /// The goal session the envelope must name; `None` refuses every envelope,
    /// because an answer bound to no session could outlive the run it was given in.
    pub session_id: Option<&'a str>,
}

/// The exact bytes of `question.json` of record `id`.
fn question_bytes(common_dir: &Path, id: &str) -> Result<Vec<u8>, String> {
    let run = RunDir::open(common_dir, false).map_err(|error| error.to_string())?;
    run.read(&["queue", id], "question.json", MAX_RECORD_BYTES)
        .map_err(|error| error.to_string())
}

/// Verifies the stored `envelope` of `signature` in `stored` mode against the
/// trust file and the pin, then checks that its body names the record, the
/// option, the exact question bytes and the note of `bound`, and that the
/// reference names its payload type and key.
///
/// # Errors
/// The first check that fails, as text; a missing trust file or pin is
/// `trust_missing`.
pub fn verify_consent(
    files: &TrustFiles,
    bound: &Bound<'_>,
    signature: &Signature,
    envelope: &[u8],
) -> Result<(), String> {
    let trust = trust::load_trust(&files.trust).map_err(|error| error.to_string())?;
    let pin = trust::load_pin(&files.pin).map_err(|error| error.to_string())?;
    let Some(session_id) = bound.session_id else {
        return Err("no_session: the goal session names no id to bind the envelope to".to_owned());
    };
    let expect = Expect {
        payload_type: TYPE_CONSENT,
        server_id: bound.origin.server_id.as_deref(),
        epoch: bound.origin.epoch.as_deref(),
        session_id: Some(session_id),
        now: 0,
        mode: Mode::Stored,
    };
    let verified = verify(envelope, &trust, &pin, &expect).map_err(|error| error.to_string())?;
    let body: ConsentBody = proto::from_slice(verified.payload())
        .map_err(|_| "envelope refused: malformed".to_owned())?;
    if body.presence != Presence::Click {
        return Err(
            "unsupported_version: the envelope carries a presence this verifier does not know"
                .to_owned(),
        );
    }
    let note_hash = bound.note.map(|note| sha256_hex(note.as_bytes()));
    let same = |signed: &str, want: &str| signed.eq_ignore_ascii_case(want);
    if signature.payload_type != TYPE_CONSENT {
        return Err("the reference names another payload type than a consent envelope".to_owned());
    }
    if body.kid != signature.kid {
        return Err("the reference names another kid than the envelope's signer".to_owned());
    }
    if body.decision_id != bound.decision {
        return Err(format!(
            "the envelope approves decision {}, not {}",
            body.decision_id, bound.decision
        ));
    }
    if body.option != bound.option {
        return Err(format!(
            "the envelope signs option {:?}, not {:?}",
            body.option, bound.option
        ));
    }
    if !same(&body.subject_sha256, &sha256_hex(bound.question)) {
        return Err("the envelope's subject is not this record's question.json".to_owned());
    }
    let note_ok = match (&body.note_sha256, &note_hash) {
        (None, None) => true,
        (Some(signed), Some(want)) => same(signed, want),
        _ => false,
    };
    if !note_ok {
        return Err("the note of the answer is not the note the envelope signed".to_owned());
    }
    Ok(())
}

/// Answers record `id` (its whole id or its unique last 6 characters) of the
/// queue under `common_dir`: writes `answer.json` or a `proposal` event, never
/// both, and the first writer wins. `verify` judges the envelope of a `signed`
/// answer once its stored bytes match the reference.
///
/// # Errors
/// [`AnswerError`] when nothing was written.
pub fn answer_with(
    common_dir: &Path,
    id: &str,
    input: &AnswerInput,
    verify: &Verify<'_>,
) -> Result<Answered, AnswerError> {
    answer_core(common_dir, id, input, verify, TrustFiles::user().as_ref())
}

/// [`answer_with`] reading the queue, and so re-proving standing answers,
/// against `files`.
fn answer_core(
    common_dir: &Path,
    id: &str,
    input: &AnswerInput,
    verify: &Verify<'_>,
    files: Option<&TrustFiles>,
) -> Result<Answered, AnswerError> {
    let queue = store::read_queue_with(common_dir, files)?.unwrap_or_default();
    let now = fold::now();
    let answered_at = jiff::Timestamp::now().to_string();
    let (stored, view) = queue.resolve(id, &now)?;
    // An answer the fold ignores (its witness or key is gone) releases nothing, so it
    // does not bar a fresh one; an answer that counts, or a settled record, does.
    let reopened = stored
        .answer
        .as_ref()
        .filter(|_| view.answer.is_none() && !view.state.is_terminal());
    if let Some(standing) = stored.answer.as_ref().filter(|_| reopened.is_none()) {
        return replay(standing, input, &view);
    }
    if view.state.is_terminal() {
        return refused(
            format!("decision {} is {}", view.question.id, view.state.as_str()),
            "raise a new decision instead",
        );
    }
    check_fields(&view, input)?;
    let one_way = view.question.class == Class::OneWay;
    let session_id = answering_session(common_dir, &view.question, input.credential)?;
    let mut witnessed = None;
    let mut corroborated = None;
    match input.credential {
        Credential::Link if one_way => {
            return refused(
                "a link answer cannot touch a one_way decision",
                "answer it with `hex queue answer`",
            );
        }
        Credential::Link => return propose(common_dir, &view, input, &now),
        Credential::Paired if one_way => {
            return refused(
                "a paired answer cannot release a one_way decision",
                "answer it with `hex queue answer`",
            );
        }
        Credential::Paired => {}
        Credential::Signed => {
            check_signed(common_dir, &view.question.id, input, verify)?;
            // The envelope just verified; the reader re-proves it wherever the answer releases.
            witnessed = one_way.then_some(true);
        }
        Credential::Typed => {
            let quote = typed_quote(input)?;
            let created = &view.question.created;
            if let Some(session_id) = &session_id {
                corroborated = transcript(session_id, created, quote);
            }
            if one_way {
                witnessed = Some(typed_witness(
                    common_dir,
                    session_id.as_deref(),
                    created,
                    &answered_at,
                    quote,
                    corroborated,
                )?);
            }
        }
    }
    let answer = Answer {
        schema_version: SCHEMA_VERSION,
        decision: view.question.id.clone(),
        option: input.option.clone(),
        note: input.note.clone(),
        credential: input.credential,
        quote: input.quote.clone(),
        corroborated,
        witnessed,
        signature: input.signature.clone(),
        origin: input.origin.clone(),
        answered_at,
    };
    let bytes = answer.encode().map_err(StoreError::from)?;
    let written = match reopened {
        Some(old) => store::supersede_answer(common_dir, old, &bytes),
        None => store::publish(common_dir, &answer.decision, "answer.json", &bytes),
    };
    match written {
        Ok(_) => {}
        Err(StoreError::Run(RunDirError::Exists(_))) => {
            return lost_race(common_dir, &answer.decision, input, files);
        }
        Err(error) => return Err(error.into()),
    }
    let mut after: Stored = stored.clone();
    after.answer = Some(answer.clone());
    Ok(Answered {
        id: answer.decision,
        state: fold::fold(&after, &now)?.state,
        credential: answer.credential,
        corroborated,
        witnessed,
        noop: false,
        proposal: false,
    })
}

/// Whether a witnessed turn holds the quote of a new `typed` `one_way` answer. Refused only when
/// turns were recorded, none holds it and the transcript does not either.
fn typed_witness(
    common_dir: &Path,
    session_id: Option<&str>,
    created: &str,
    answered_at: &str,
    quote: &str,
    corroborated: Option<bool>,
) -> Result<bool, AnswerError> {
    let seen = witness(common_dir, session_id, created, answered_at, quote);
    if !seen.held && seen.recorded && corroborated != Some(true) {
        return Err(AnswerError::NotWitnessed(
            "not_witnessed: turns were recorded for the goal session after this decision was raised, and none holds the quote"
                .to_owned(),
        ));
    }
    Ok(seen.held)
}

/// The client session that proves an answer to `question`. An orphaned record
/// (`adr_0036` C-3616), whose goal has no single session, refuses every answer
/// that needs one: a signed one and a typed `one_way` one.
fn answering_session(
    common_dir: &Path,
    question: &Question,
    credential: Credential,
) -> Result<Option<String>, AnswerError> {
    let session = session::of_goal(common_dir, &question.goal);
    let proved = credential == Credential::Signed
        || (question.class == Class::OneWay && credential == Credential::Typed);
    if proved && session.is_none() {
        let goal = &question.goal;
        let orphan = session::slots(common_dir).into_iter().find(|slot| {
            slot.orphaned
                && slot.session.as_ref().is_ok_and(|s| {
                    s.goal_file.as_deref() == Some(goal)
                        && (s.live() || s.state.as_deref() == Some("done"))
                })
        });
        // A moved worktree still holds the goal's own session, so its repair keeps the proof.
        let way = orphan.map_or_else(
            || format!("start {goal} again and answer there"),
            |slot| {
                format!(
                    "run `git worktree repair <its new path>` and answer again if the worktree \
                     `{}` was moved; if it was deleted, start {goal} again and answer there",
                    slot.worktree.display()
                )
            },
        );
        return refused(
            format!("no single goal session of {goal} is left to prove this answer"),
            format!("{way}, or run `hex queue withdraw {}`", question.id),
        );
    }
    Ok(session.and_then(|session| session.session_id))
}

/// The standing answer is the same one the input carries, or a refusal.
fn replay(standing: &Answer, input: &AnswerInput, view: &Folded) -> Result<Answered, AnswerError> {
    let same = standing.option == input.option
        && standing.note == input.note
        && standing.credential == input.credential
        && standing.quote == input.quote
        && standing.signature == input.signature;
    if !same {
        return refused(
            format!(
                "decision {} already has a different answer",
                view.question.id
            ),
            "the first answer stands; raise a new decision to change it",
        );
    }
    Ok(Answered {
        id: view.question.id.clone(),
        state: view.state,
        credential: standing.credential,
        corroborated: standing.corroborated,
        witnessed: standing.witnessed,
        noop: true,
        proposal: false,
    })
}

/// Another writer published `answer.json` between the read and the link: the
/// loser answers as a replay of the winner, or is refused.
fn lost_race(
    common_dir: &Path,
    id: &str,
    input: &AnswerInput,
    files: Option<&TrustFiles>,
) -> Result<Answered, AnswerError> {
    let queue = store::read_queue_with(common_dir, files)?.unwrap_or_default();
    let (stored, view) = queue.resolve(id, &fold::now())?;
    match &stored.answer {
        Some(standing) => replay(standing, input, &view),
        None => refused(
            "the answer file appeared and vanished",
            "run the answer again",
        ),
    }
}

fn check_fields(view: &Folded, input: &AnswerInput) -> Result<(), AnswerError> {
    if !view
        .question
        .options
        .iter()
        .any(|option| option.key == input.option)
    {
        return refused(
            format!(
                "decision {} has no option {:?}",
                view.question.id, input.option
            ),
            "choose one of the option keys `hex queue show` prints",
        );
    }
    // A link credential never becomes an answer, so the length checks run on a typed twin.
    let probe = Answer {
        schema_version: SCHEMA_VERSION,
        decision: view.question.id.clone(),
        option: input.option.clone(),
        note: input.note.clone(),
        credential: Credential::Typed,
        quote: input.quote.clone(),
        corroborated: None,
        witnessed: None,
        signature: None,
        origin: input.origin.clone(),
        answered_at: fold::now(),
    };
    probe.validate().map_err(StoreError::from)?;
    Ok(())
}

/// A `link` input: a proposal event that changes no state.
fn propose(
    common_dir: &Path,
    view: &Folded,
    input: &AnswerInput,
    now: &str,
) -> Result<Answered, AnswerError> {
    let held: Vec<&Event> = view
        .events
        .iter()
        .filter(|event| event.kind == EventKind::Proposal)
        .collect();
    let same = held.iter().any(|event| {
        event.data.get("option").and_then(Value::as_str) == Some(input.option.as_str())
            && event.data.get("note").and_then(Value::as_str) == input.note.as_deref()
    });
    if !same && held.len() >= MAX_PROPOSALS {
        return refused(
            format!(
                "decision {} already holds {MAX_PROPOSALS} proposals",
                view.question.id
            ),
            "answer it with `hex queue answer`",
        );
    }
    let proposed = |noop| Answered {
        id: view.question.id.clone(),
        state: view.state,
        credential: Credential::Link,
        corroborated: None,
        witnessed: None,
        noop,
        proposal: true,
    };
    if same {
        return Ok(proposed(true));
    }
    let by = match input.origin.surface {
        Surface::Cli => "meta",
        Surface::Console => "console",
        Surface::Gate => "gate",
    };
    let event = Event {
        schema_version: SCHEMA_VERSION,
        decision: view.question.id.clone(),
        kind: EventKind::Proposal,
        at: now.to_owned(),
        by: by.to_owned(),
        data: json!({
            "option": input.option,
            "note": input.note,
            "credential": "link",
            "origin": input.origin,
        }),
    };
    store::append_event(common_dir, &event)?;
    Ok(proposed(false))
}

/// A `signed` input: its envelope is stored under `hex/consent/` with the
/// bytes the reference names, and the verifier accepts it.
fn check_signed(
    common_dir: &Path,
    id: &str,
    input: &AnswerInput,
    verify: &Verify<'_>,
) -> Result<(), AnswerError> {
    let Some(signature) = &input.signature else {
        return refused(
            "a signed answer names its envelope",
            "send the signature reference with the answer",
        );
    };
    if signature.record_id != id {
        return refused(
            format!("the envelope approves {}, not {id}", signature.record_id),
            "send the envelope of this decision",
        );
    }
    let run = RunDir::open(common_dir, false).map_err(StoreError::from)?;
    let name = format!("{id}.json");
    let bytes = match run.read(&["consent"], &name, MAX_ENVELOPE_BYTES) {
        Ok(bytes) => bytes,
        Err(RunDirError::Missing(_)) => {
            return refused(
                "the consent envelope is not stored",
                "store the envelope under hex/consent/ before the answer",
            );
        }
        Err(error) => return Err(StoreError::from(error).into()),
    };
    if sha256_hex(&bytes) != signature.envelope_sha256.to_ascii_lowercase() {
        return refused(
            "the stored envelope does not match its reference",
            "store the envelope the reference names",
        );
    }
    verify(signature, &bytes).or_else(|why| {
        refused(
            format!("the signed answer is refused, failing closed: {why}"),
            "pin a trust key and send an envelope that verifies",
        )
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |text, byte| format!("{text}{byte:02x}"))
}

/// The quote of a `typed` input.
fn typed_quote(input: &AnswerInput) -> Result<&str, AnswerError> {
    match input.quote.as_deref() {
        Some(quote) if !quote.trim().is_empty() => Ok(quote),
        _ => refused(
            "a typed answer carries the human's words",
            "pass the message the human typed as the quote",
        ),
    }
}

/// The verdict on the answer of `stored`, where it would release a `one_way`
/// record: `Some(true)` proved, `Some(false)` counted without a witnessed turn
/// (`typed` only), `None` refused. A `typed` answer follows the rule it was
/// accepted by, over the turns up to `answered_at`; a `signed` answer's stored
/// envelope verifies against `files` and names `session_id`. The `witnessed`
/// flag in `answer.json` is read in one case: the record is old enough for the
/// sweep to have removed the turn the flag stands for.
pub(super) fn proves(
    common_dir: &Path,
    files: Option<&TrustFiles>,
    stored: &Stored,
) -> Option<bool> {
    let answer = stored.answer.as_ref()?;
    match answer.credential {
        Credential::Typed => {
            let quote = answer.quote.as_deref().filter(|q| !q.trim().is_empty())?;
            let session_id = goal_session_id(common_dir, &stored.question.goal);
            let created = &stored.question.created;
            let seen = witness(
                common_dir,
                session_id.as_deref(),
                created,
                &answer.answered_at,
                quote,
            );
            // The sweep may have removed the turn that held the quote of a record this old.
            let swept = created
                .parse::<jiff::Timestamp>()
                .is_ok_and(|at| jiff::Timestamp::now().duration_since(at).unsigned_abs() > KEEP);
            let was_held = swept && answer.witnessed == Some(true);
            (seen.held || was_held || !seen.recorded || answer.corroborated == Some(true))
                .then_some(seen.held || was_held)
        }
        Credential::Signed => files.and_then(|files| {
            let input = AnswerInput {
                option: answer.option.clone(),
                note: answer.note.clone(),
                credential: Credential::Signed,
                quote: answer.quote.clone(),
                signature: answer.signature.clone(),
                origin: answer.origin.clone(),
            };
            let verify = consent_verifier(common_dir, files, &input);
            check_signed(common_dir, &stored.question.id, &input, &verify)
                .is_ok()
                .then_some(true)
        }),
        Credential::Paired | Credential::Link => None,
    }
}

/// One witnessed turn of the console.
#[derive(Deserialize)]
struct Turn {
    session_id: String,
    at: String,
    text: String,
}

/// What the turn witness says about a quote.
#[derive(Default)]
struct Witness {
    /// A turn between the record's creation and the answer holds the quote.
    held: bool,
    /// Any turn was recorded in that window.
    recorded: bool,
}

/// Reads the witnessed turns of `session_id` from `created` to `until`, the
/// answer's time (now when it does not parse). No session id, no witness directory, a witness directory
/// that is a link, an unparseable `created`, an unreadable file and a turn a
/// client wrapper marks as machine-made all count as no turn. `created` is
/// cut to the second, so an equal stamp counts.
fn witness(
    common_dir: &Path,
    session_id: Option<&str>,
    created: &str,
    until: &str,
    quote: &str,
) -> Witness {
    let mut seen = Witness::default();
    let (Some(session_id), Ok(created)) = (session_id, created.parse::<jiff::Timestamp>()) else {
        return seen;
    };
    let until = until
        .parse::<jiff::Timestamp>()
        .unwrap_or_else(|_| jiff::Timestamp::now());
    let dir = paths::witness_dir(common_dir);
    // Through a link the reader would take files the console never wrote.
    if !fs::symlink_metadata(&dir).is_ok_and(|meta| meta.is_dir()) {
        return seen;
    }
    let Ok(entries) = fs::read_dir(&dir) else {
        return seen;
    };
    for turn in entries
        .flatten()
        .filter_map(|entry| read_turn(&entry.path()))
    {
        let Ok(at) = turn.at.parse::<jiff::Timestamp>() else {
            continue;
        };
        if turn.session_id == session_id
            && (created..=until).contains(&at)
            && !is_machine_turn(&turn.text)
        {
            seen.held |= turn.text.contains(quote);
            seen.recorded = true;
        }
    }
    seen
}

/// Opens `path` without following a link and keeps regular files only. The
/// open never blocks, so a FIFO swapped in is refused by its type, not waited on.
fn open_regular(path: &Path) -> Option<File> {
    #[cfg(unix)]
    let file = {
        use rustix::fs::{Mode, OFlags};
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        File::from(rustix::fs::open(path, flags, Mode::empty()).ok()?)
    };
    #[cfg(not(unix))]
    let file = {
        if fs::symlink_metadata(path).ok()?.file_type().is_symlink() {
            return None;
        }
        File::open(path).ok()?
    };
    file.metadata().ok()?.is_file().then_some(file)
}

/// The turn a witness file holds: a regular file of at most
/// [`MAX_WITNESS_BYTES`], JSON of schema version 1 (an absent version counts as 1).
fn read_turn(path: &Path) -> Option<Turn> {
    let mut bytes = Vec::new();
    open_regular(path)?
        .take(MAX_WITNESS_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if u64::try_from(bytes.len()).ok()? > MAX_WITNESS_BYTES {
        return None;
    }
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let version = value.get("schema_version").map_or(Some(1), Value::as_u64)?;
    if version > 1 {
        return None;
    }
    serde_json::from_value(value).ok()
}

/// Where Claude Code keeps the transcript of `session_id`, when it is there.
fn transcript_file(session_id: &str) -> Option<PathBuf> {
    if !paths::is_safe_component(session_id) {
        return None;
    }
    let config = std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".claude")))?;
    let mut dirs: Vec<PathBuf> = fs::read_dir(config.join("projects"))
        .ok()?
        .flatten()
        .map(|dir| dir.path())
        .collect();
    // Directory order is the file system's; sorted, the same session id finds the same file.
    dirs.sort();
    dirs.into_iter()
        .map(|dir| dir.join(format!("{session_id}.jsonl")))
        .find(|file| file.is_file())
}

/// The human-typed texts of one transcript line; sub-agent turns and the
/// assistant's own lines hold none.
fn user_texts(line: &Value) -> Vec<&str> {
    if line.get("isSidechain") == Some(&Value::Bool(true)) {
        return Vec::new();
    }
    let Some(message) = line.get("message").filter(|m| m["role"] == "user") else {
        return Vec::new();
    };
    match &message["content"] {
        Value::String(text) => vec![text.as_str()],
        Value::Array(blocks) => blocks
            .iter()
            .filter(|block| block["type"] == "text")
            .filter_map(|block| block["text"].as_str())
            .collect(),
        _ => Vec::new(),
    }
}

/// Whether the transcript of `session_id` holds `quote` in a user message at
/// or after `created`; `None` when the transcript cannot be read in full: a
/// read error, a line that is not UTF-8, or more than [`MAX_TRANSCRIPT_BYTES`].
/// The format is the client's and undocumented, so a line that does not fit is
/// skipped.
fn transcript(session_id: &str, created: &str, quote: &str) -> Option<bool> {
    let created: jiff::Timestamp = created.parse().ok()?;
    let file = File::open(transcript_file(session_id)?).ok()?;
    // The transcript holds the quote JSON-escaped, so look for that form.
    let needle = serde_json::to_string(quote).ok()?;
    let needle = needle.get(1..needle.len().checked_sub(1)?)?;
    let mut reader = BufReader::new(file.take(MAX_TRANSCRIPT_BYTES + 1));
    let mut seen = 0_u64;
    let mut text = String::new();
    loop {
        text.clear();
        // A read error or a non-UTF-8 line means the file was not read in full: no verdict.
        let read = reader.read_line(&mut text).ok()?;
        if read == 0 {
            return Some(false);
        }
        seen += read as u64;
        if seen > MAX_TRANSCRIPT_BYTES {
            return None;
        }
        if !text.contains(needle) {
            continue;
        }
        let Ok(line) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let after = line
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(|at| at.parse::<jiff::Timestamp>().ok())
            .is_some_and(|at| at >= created);
        if after && user_texts(&line).iter().any(|text| text.contains(quote)) {
            return Some(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unparseable_created_counts_as_no_match_even_beside_a_matching_turn() {
        let common = tempfile::tempdir().expect("a temp dir");
        let dir = paths::witness_dir(common.path());
        fs::create_dir_all(&dir).expect("mkdir");
        let turn = serde_json::json!({
            "schema_version": 1, "session_id": "s-1", "kind": "prompt",
            "id": "p1", "at": "2026-12-05T12:00:00Z", "text": "go with a",
        });
        fs::write(dir.join("t.json"), turn.to_string()).expect("write");
        let seen = |created| {
            witness(
                common.path(),
                Some("s-1"),
                created,
                "2026-12-05T13:00:00Z",
                "go with a",
            )
        };
        assert!(seen("2026-12-05T11:00:00Z").held);
        assert!(!seen("yesterday").held);
    }
}
