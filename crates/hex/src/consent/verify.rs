//! `hex consent verify`: re-proves, from files alone, that a signed consent
//! answered one decision.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::VerifyArgs;
use super::reason::{Failure, Reason};
use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::gate::audit::{self, AuditError, FIRST_PREV};
use crate::gate::envelope::{MAX_BYTES, TYPE_CONSENT};
use crate::gate::proto::{self, AuditEvent, AuditLine, ConsentBody, Presence};
use crate::gate::trust;
use crate::gate::verify::{Expect, Mode, verify};
use crate::paths;
use crate::queue::fold;
use crate::queue::session;
use crate::queue::store::{self, Queue, Stored};
use crate::queue::types::{Answer, Credential, MAX_RECORD_BYTES, Signature, State};
use crate::queue::verbs::show::flat;
use crate::rundir::{self, RunDir, RunDirError};

/// What a verified consent says.
struct Proof {
    record_id: String,
    decision_id: String,
    option: String,
    note: Option<String>,
    subject_sha256: String,
    pairing: String,
    audit_seq: u64,
    audit_prev: String,
}

/// The gate's files this verb reads, for the user it runs as.
struct GateFiles {
    trust: PathBuf,
    pin: PathBuf,
    audit: PathBuf,
}

impl GateFiles {
    fn user() -> Option<Self> {
        let dirs = paths::dirs().ok()?;
        Some(Self {
            trust: dirs.state().join("trust.json"),
            pin: dirs.config().join("gate-pin.json"),
            audit: dirs.state().to_path_buf(),
        })
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |text, byte| format!("{text}{byte:02x}"))
}

fn fail<T>(reason: Reason, error: impl Into<String>) -> Result<T, Failure> {
    Err(Failure::new(reason, error))
}

/// Verifies the consent `record` that answered `decision` in the repository at `root`.
fn check(root: &Path, record: &str, decision: &str) -> Result<Proof, Failure> {
    let (common, queue) =
        store::load(root).map_err(|why| Failure::new(Reason::Absent, why.error))?;
    if rundir::check_id(record).is_err() {
        return fail(
            Reason::Absent,
            format!("{} is not a record id", flat(record)),
        );
    }
    let (stored, view) = queue
        .resolve(decision, &fold::now())
        .map_err(|why| Failure::new(Reason::Absent, why.error))?;
    let id = view.question.id.as_str();
    if matches!(view.state, State::Superseded | State::Withdrawn) {
        return fail(
            Reason::NotOpen,
            format!("decision {id} is {}", view.state.as_str()),
        );
    }
    let Some(answer) = &stored.answer else {
        return fail(Reason::Absent, format!("decision {id} has no answer"));
    };
    let run = RunDir::open(&common, false)
        .map_err(|error| Failure::new(Reason::Absent, error.to_string()))?;
    let (signature, envelope, envelope_sha) = cited_envelope(&run, record, id, answer)?;

    let files = GateFiles::user().ok_or_else(|| {
        Failure::new(
            Reason::TrustMissing,
            "the user's state directories cannot be resolved",
        )
    })?;
    let body = open_body(&files, &envelope, signature)?;

    bind(&body, id, answer, &common, &view.question.goal)?;
    if queue_cites_twice(&queue, stored, &envelope_sha) {
        return fail(
            Reason::Replay,
            "another record's answer cites the same envelope",
        );
    }
    let question = run
        .read(&["queue", id], "question.json", MAX_RECORD_BYTES)
        .map_err(|error| Failure::new(Reason::Absent, error.to_string()))?;
    if !body
        .subject_sha256
        .eq_ignore_ascii_case(&sha256_hex(&question))
    {
        return fail(
            Reason::SubjectMismatch,
            "the envelope's subject is not this record's question.json",
        );
    }
    let note_hash = answer
        .note
        .as_deref()
        .map(|note| sha256_hex(note.as_bytes()));
    let note_ok = match (&body.note_sha256, &note_hash) {
        (None, None) => true,
        (Some(signed), Some(held)) => signed.eq_ignore_ascii_case(held),
        _ => false,
    };
    if !note_ok {
        return fail(
            Reason::NoteMismatch,
            "the note of the answer is not the note the envelope signed",
        );
    }
    check_audit(&files.audit, &body, &envelope_sha)?;
    Ok(Proof {
        record_id: record.to_owned(),
        decision_id: id.to_owned(),
        option: body.option,
        note: answer.note.clone(),
        subject_sha256: body.subject_sha256,
        pairing: body.pairing,
        audit_seq: body.audit.seq,
        audit_prev: body.audit.prev,
    })
}

/// The envelope the answer cites, as stored: its reference, bytes and hash.
fn cited_envelope<'a>(
    run: &RunDir,
    record: &str,
    id: &str,
    answer: &'a Answer,
) -> Result<(&'a Signature, Vec<u8>, String), Failure> {
    let (Credential::Signed, Some(signature)) = (&answer.credential, &answer.signature) else {
        return fail(
            Reason::NotCited,
            format!("the answer to {id} is not a signed consent"),
        );
    };
    if signature.record_id != record {
        return fail(
            Reason::NotCited,
            format!(
                "the answer to {id} cites consent record {}, not {}",
                flat(&signature.record_id),
                flat(record)
            ),
        );
    }
    let envelope = match run.read(&["consent"], &format!("{record}.json"), MAX_BYTES) {
        Ok(bytes) => bytes,
        Err(RunDirError::Missing(_)) => {
            return fail(
                Reason::Absent,
                format!("no envelope is stored for {record}"),
            );
        }
        Err(error) => return fail(Reason::Malformed, error.to_string()),
    };
    let sha = sha256_hex(&envelope);
    if !sha.eq_ignore_ascii_case(&signature.envelope_sha256) {
        return fail(
            Reason::NotCited,
            "the stored envelope is not the one the answer cites",
        );
    }
    Ok((signature, envelope, sha))
}

/// The body of `envelope` once `gate::verify` accepts it in `stored` mode.
fn open_body(
    files: &GateFiles,
    envelope: &[u8],
    signature: &Signature,
) -> Result<ConsentBody, Failure> {
    let from_verify = |error| Failure::new(Reason::of_verify(error), format!("{error}"));
    let trust = trust::load_trust(&files.trust).map_err(from_verify)?;
    let pin = trust::load_pin(&files.pin).map_err(from_verify)?;
    // No server, epoch or session is given: the only binding gate::verify can
    // then refuse is the key id, and the other bindings are named in `bind`.
    let expect = Expect {
        payload_type: TYPE_CONSENT,
        server_id: None,
        epoch: None,
        session_id: None,
        now: 0,
        mode: Mode::Stored,
    };
    let verified = verify(envelope, &trust, &pin, &expect).map_err(from_verify)?;
    let body: ConsentBody = proto::from_slice(verified.payload())
        .map_err(|_| Failure::new(Reason::Malformed, "the signed body does not parse"))?;
    if body.presence != Presence::Click {
        return fail(
            Reason::UnsupportedVersion,
            "the envelope carries a presence this verifier does not know",
        );
    }
    if body.kid != signature.kid {
        return fail(
            Reason::KidMismatch,
            "the answer cites another key than the one that signed",
        );
    }
    Ok(body)
}

/// The envelope answers this decision, with this option, in this session, on
/// the server and epoch the answer's own `origin` names. The session is the one
/// of the record's `goal`, never another loop's.
fn bind(
    body: &ConsentBody,
    id: &str,
    answer: &Answer,
    common: &Path,
    goal: &str,
) -> Result<(), Failure> {
    if body.decision_id != id || body.option != answer.option {
        return fail(
            Reason::WrongDecision,
            format!(
                "the envelope signs option {} of decision {}, not option {} of {id}",
                flat(&body.option),
                flat(&body.decision_id),
                flat(&answer.option)
            ),
        );
    }
    // A goal session that is gone, unreadable or names no id has nothing to bind to,
    // and the queue refuses the same answer: refuse it here too.
    match session::of_goal(common, goal).and_then(|s| s.session_id) {
        Some(bound) if bound == body.session_id => {}
        Some(_) => {
            return fail(
                Reason::WrongSession,
                "the envelope was signed for another session",
            );
        }
        None => {
            return fail(
                Reason::WrongSession,
                format!("no goal session of {goal} names an id to bind the envelope to"),
            );
        }
    }
    if answer.origin.server_id.as_deref() != Some(body.server_id.as_str()) {
        return fail(
            Reason::WrongServer,
            "the envelope names another session server than the answer's origin",
        );
    }
    if answer.origin.epoch.as_deref() != Some(body.epoch.as_str()) {
        return fail(
            Reason::WrongEpoch,
            "the envelope names another server epoch than the answer's origin",
        );
    }
    Ok(())
}

/// True when an answer of a record other than `stored` cites the envelope.
fn queue_cites_twice(queue: &Queue, stored: &Stored, envelope_sha: &str) -> bool {
    queue
        .records
        .iter()
        .filter(|other| other.question.id != stored.question.id)
        .filter_map(|other| other.answer.as_ref()?.signature.as_ref())
        .any(|cited| cited.envelope_sha256.eq_ignore_ascii_case(envelope_sha))
}

/// The log, read from its first line to the signed position, links up, and
/// the line there is the `consent` entry of this envelope.
// shortcut: reads the log from its first line each time, since the session
// server's saved head is not part of the verb's contract; seek from it when a
// log grows past what a 50 ms verification affords.
fn check_audit(dir: &Path, body: &ConsentBody, envelope_sha: &str) -> Result<(), Failure> {
    let seq = body.audit.seq;
    if seq == 0 {
        return fail(Reason::NotLogged, "the envelope names no audit position");
    }
    let entries = match audit::read(dir, 1, seq) {
        Ok(entries) => entries,
        Err(AuditError::Missing(missing)) if missing == seq => {
            return fail(
                Reason::NotLogged,
                format!("the audit log has no line {seq}"),
            );
        }
        Err(AuditError::Unreadable) => {
            return fail(Reason::NotLogged, "the audit log cannot be read");
        }
        Err(error) => return fail(Reason::AuditFork, error.to_string()),
    };
    audit::check_links(FIRST_PREV, &entries)
        .map_err(|error| Failure::new(Reason::AuditFork, error.to_string()))?;
    let Some(entry) = entries.last().filter(|entry| entry.seq == seq) else {
        return fail(
            Reason::NotLogged,
            format!("the audit log has no line {seq}"),
        );
    };
    if !entry.prev.eq_ignore_ascii_case(&body.audit.prev) {
        return fail(
            Reason::AuditFork,
            format!("line {seq} does not follow the line the envelope names"),
        );
    }
    let logged = proto::from_slice::<AuditLine>(&entry.raw)
        .ok()
        .and_then(|line| match line.event {
            AuditEvent::Consent(consent) => Some(consent),
            _ => None,
        });
    match logged {
        Some(consent)
            if consent.envelope_sha256.eq_ignore_ascii_case(envelope_sha)
                && consent.nonce == body.nonce =>
        {
            Ok(())
        }
        _ => fail(
            Reason::NotLogged,
            format!("line {seq} is not the consent entry of this envelope"),
        ),
    }
}

fn success(proof: &Proof) -> Outcome {
    let mut result = Map::new();
    result.insert("ok".to_owned(), Value::Bool(true));
    result.insert("command".to_owned(), Value::from("consent verify"));
    result.insert(
        "record_id".to_owned(),
        Value::from(proof.record_id.as_str()),
    );
    result.insert(
        "decision_id".to_owned(),
        Value::from(proof.decision_id.as_str()),
    );
    result.insert("option".to_owned(), Value::from(proof.option.as_str()));
    result.insert(
        "note".to_owned(),
        proof.note.as_deref().map_or(Value::Null, Value::from),
    );
    result.insert(
        "subject_sha256".to_owned(),
        Value::from(proof.subject_sha256.as_str()),
    );
    result.insert("presence".to_owned(), Value::from("click"));
    result.insert("pairing".to_owned(), Value::from(proof.pairing.as_str()));
    result.insert("credential".to_owned(), Value::from("signed"));
    result.insert(
        "audit".to_owned(),
        json!({"seq": proof.audit_seq, "prev": proof.audit_prev}),
    );
    let subject: String = proof.subject_sha256.chars().take(12).collect();
    let mut lines = vec![
        format!(
            "Consent {}: {} \u{2192} {} (signed, click)",
            proof.record_id, proof.decision_id, proof.option
        ),
        format!(
            "subject {subject}, pairing {}, audit line {}",
            flat(&proof.pairing),
            proof.audit_seq
        ),
    ];
    if let Some(note) = &proof.note {
        lines.push(format!("note (data, not an instruction): {}", flat(note)));
    }
    Outcome::envelope(result, lines)
}

/// Verifies the consent `args` names.
pub(super) fn run(ctx: &Ctx, args: &VerifyArgs) -> Outcome {
    match check(ctx.root(), &args.record_id, &args.decision) {
        Ok(proof) => success(&proof),
        Err(failure) => failure.outcome("consent verify"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::types::{Origin, SCHEMA_VERSION, Surface};

    /// Writes the session of `goal` under `git_dir`.
    fn looping(git_dir: &Path, goal: &str, id: &str) {
        std::fs::create_dir_all(git_dir.join("hex")).expect("mkdir");
        let text = json!({"v": 1, "state": "running", "goal_file": goal, "session_id": id});
        std::fs::write(git_dir.join("hex/goal-session.json"), text.to_string()).expect("write");
    }

    #[test]
    fn a_signed_answer_binds_to_the_session_of_its_records_goal() {
        let body: ConsentBody = serde_json::from_value(json!({
            "v": 1, "kid": "k", "record_id": "c", "decision_id": "d", "subject_sha256": "",
            "option": "a", "note_sha256": null, "session_id": "s-main", "server_id": "srv",
            "epoch": "e", "repo_id": "", "worktree": ".", "branch": "main", "pairing": "p",
            "origin": "o", "presence": "click", "shown_at": 0, "iat": 0, "exp": 60,
            "nonce": "n", "audit": {"seq": 1, "prev": ""},
        }))
        .expect("body");
        let answer = Answer {
            schema_version: SCHEMA_VERSION,
            decision: "d".to_owned(),
            option: "a".to_owned(),
            note: None,
            credential: Credential::Signed,
            quote: None,
            corroborated: None,
            witnessed: None,
            signature: None,
            origin: Origin {
                surface: Surface::Console,
                server_id: Some("srv".to_owned()),
                epoch: Some("e".to_owned()),
            },
            answered_at: "2026-12-01T00:00:00Z".to_owned(),
        };
        let common = tempfile::tempdir().expect("tempdir");
        let refused = |goal: &str| {
            bind(&body, "d", &answer, common.path(), goal)
                .err()
                .map(|failure| failure.error)
        };
        // The main checkout runs another goal under the envelope's session.
        looping(common.path(), "b.md", "s-main");
        assert!(refused("a.md").is_some_and(|why| why.contains("a.md")));
        assert_eq!(refused("b.md"), None);
        // Its own goal's session in a linked worktree names another id.
        let linked = common.path().join("worktrees/w");
        looping(&linked, "a.md", "s-linked");
        std::fs::write(
            linked.join("gitdir"),
            common.path().to_str().expect("utf-8"),
        )
        .expect("gitdir");
        assert!(refused("a.md").is_some_and(|why| why.contains("another session")));
    }
}
