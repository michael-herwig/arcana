//! What a `signed` decision answer adds to its frame, read from the queue
//! record the answer was written to. Nothing is verified here: the frame
//! is a claim, and the agent runs `hex consent verify`.

use std::path::Path;

use sha2::{Digest, Sha256};

use crate::console::model::{Credential, InboxItem, InboxKind};
use crate::queue::types::{Answer, Credential as AnswerCredential, MAX_RECORD_BYTES, Question};
use crate::rundir::RunDir;

/// Hex characters of the subject hash a frame shows.
const SUBJECT_CHARS: usize = 12;

/// The facts of a signed answer a frame states.
pub(super) struct Consent {
    pub(super) decision: String,
    pub(super) class: &'static str,
    pub(super) record_id: String,
    pub(super) subject: String,
    pub(super) option: String,
    pub(super) note: Option<String>,
}

/// The consent facts of `item`, or `None` unless the item, its credential and
/// the stored answer all say `signed` for one decision.
pub(super) fn read(common_dir: &Path, item: &InboxItem) -> Option<Consent> {
    if item.kind != InboxKind::DecisionAnswer || item.credential != Credential::Signed {
        return None;
    }
    let decision = item.decision.as_deref()?;
    let run = RunDir::open(common_dir, false).ok()?;
    let read = |name| run.read(&["queue", decision], name, MAX_RECORD_BYTES).ok();
    let question_bytes = read("question.json")?;
    let question = Question::decode(&question_bytes).ok()?;
    let answer = Answer::decode(&read("answer.json")?).ok()?;
    if question.id != decision
        || answer.decision != decision
        || answer.credential != AnswerCredential::Signed
    {
        return None;
    }
    let signature = answer.signature?;
    let digest = Sha256::digest(&question_bytes);
    let subject = digest
        .iter()
        .fold(String::new(), |text, byte| format!("{text}{byte:02x}"))
        .chars()
        .take(SUBJECT_CHARS)
        .collect();
    Some(Consent {
        decision: question.id,
        class: question.class.as_str(),
        record_id: signature.record_id,
        subject,
        option: answer.option,
        note: answer.note,
    })
}
