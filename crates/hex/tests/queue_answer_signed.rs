//! `queue::answer` with the `signed` credential: the envelope is verified in
//! stored mode against the trust file and the pin, bound to the record, the
//! option, the note and the server, and the credential table holds.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::fs;
use std::path::PathBuf;

use common::loopfix::{LoopFix, sample_question};
use hex::queue::answer::{AnswerError, AnswerInput, Answered, TrustFiles, answer_in};
use hex::queue::store;
use hex::queue::types::{
    Answer, Artifact, Class, Credential, EventKind, Kind, Origin, Question, QuestionOption,
    Signature, State, Surface,
};
use hex::rundir::RunDir;
use hex::ulid;
use hex_testkit::gate::{ConsentSpec, Forger, GateEnv, TYPE_CONSENT, now_secs, sha256_hex};
use serde_json::json;

const SERVER: &str = "srv-1";
const EPOCH: &str = "01JEPOCH";
/// The goal session id `LoopFix::session` writes.
const SESSION: &str = "s-1";

fn must<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

/// A repository with one record, a trusted and pinned signer and the files
/// the verifier reads.
struct Case {
    fix: LoopFix,
    env: GateEnv,
    signer: Forger,
    id: String,
}

fn consent_options() -> Vec<QuestionOption> {
    ["Approve", "Reject"]
        .iter()
        .zip(["a", "b"])
        .map(|(label, key)| QuestionOption {
            key: key.to_owned(),
            label: (*label).to_owned(),
            consequence: format!("{label} the file"),
            value: None,
        })
        .collect()
}

fn consent_question(id: &str) -> Question {
    let mut question = sample_question(id);
    question.kind = Kind::Consent;
    question.class = Class::OneWay;
    question.options = consent_options();
    question.artifact = Some(Artifact::File {
        path: "design.md".to_owned(),
        blob_sha: "a".repeat(40),
    });
    question
}

fn case_of(question: &Question) -> Case {
    let fix = LoopFix::new();
    fix.session(&[("queue", json!(1))]);
    fix.write_question(question);
    Case {
        fix,
        env: must(GateEnv::new(), "a gate env"),
        signer: Forger::new("signer"),
        id: question.id.clone(),
    }
}

fn consent_case() -> Case {
    case_of(&consent_question(&ulid::record_id()))
}

fn decision_case(class: Class) -> Case {
    let mut question = sample_question(&ulid::record_id());
    question.class = class;
    case_of(&question)
}

fn gate_origin() -> Origin {
    Origin {
        surface: Surface::Gate,
        server_id: Some(SERVER.to_owned()),
        epoch: Some(EPOCH.to_owned()),
    }
}

fn input(credential: Credential, option: &str) -> AnswerInput {
    AnswerInput {
        option: option.to_owned(),
        note: None,
        credential,
        quote: None,
        signature: None,
        origin: gate_origin(),
    }
}

impl Case {
    fn common(&self) -> PathBuf {
        self.fix.common_dir()
    }

    fn files(&self) -> TrustFiles {
        TrustFiles::new(self.env.trust_path(), self.env.pin_path())
    }

    /// Trust file and pin for the signer.
    fn install(&self) {
        must(self.signer.install(&self.env), "trust and pin");
    }

    /// The exact bytes of this record's `question.json`.
    fn question_bytes(&self) -> Vec<u8> {
        let path = self
            .common()
            .join("hex/queue")
            .join(&self.id)
            .join("question.json");
        must(fs::read(path), "question.json")
    }

    /// The body a click on `option` would sign, bound to this record and server.
    fn spec(&self, option: &str) -> ConsentSpec {
        let mut spec = ConsentSpec::new("C01", &self.id, option);
        spec.subject_sha256 = sha256_hex(&self.question_bytes());
        SERVER.clone_into(&mut spec.server_id);
        EPOCH.clone_into(&mut spec.epoch);
        SESSION.clone_into(&mut spec.session_id);
        spec
    }

    /// Stores `envelope` under `hex/consent/` and returns its reference.
    fn store(&self, envelope: &[u8], kid: &str) -> Signature {
        let run = must(RunDir::open(&self.common(), true), "run dir");
        must(
            run.replace(&["consent"], &format!("{}.json", self.id), envelope),
            "envelope",
        );
        Signature {
            payload_type: TYPE_CONSENT.to_owned(),
            kid: kid.to_owned(),
            record_id: self.id.clone(),
            envelope_sha256: sha256_hex(envelope),
        }
    }

    /// A signed input for `spec`, its envelope stored.
    fn signed(&self, spec: &ConsentSpec) -> AnswerInput {
        let reference = self.store(&self.signer.consent(spec), self.signer.kid());
        AnswerInput {
            signature: Some(reference),
            ..input(Credential::Signed, &spec.option)
        }
    }

    fn answer(&self, input: &AnswerInput) -> Result<Answered, AnswerError> {
        answer_in(&self.common(), &self.id, input, &self.files())
    }

    fn stored(&self) -> Option<Answer> {
        must(store::read_all(&self.common()), "queue reads")
            .into_iter()
            .find(|stored| stored.question.id == self.id)
            .and_then(|stored| stored.answer)
    }
}

fn refusal(result: Result<Answered, AnswerError>) -> String {
    match result {
        Err(error) => error.to_string(),
        Ok(done) => panic!("the answer was accepted: {done:?}"),
    }
}

// The pin

#[test]
fn no_pin_refused() {
    let case = consent_case();
    must(
        fs::write(
            case.env.trust_path(),
            Forger::trust_file(&[&case.signer]).to_string(),
        ),
        "trust file",
    );
    let input = case.signed(&case.spec("a"));
    let why = refusal(case.answer(&input));
    assert!(why.contains("trust_missing"), "{why}");
    assert!(case.stored().is_none());
}

#[test]
fn no_trust_file_refused_even_with_a_pin() {
    let case = consent_case();
    must(
        fs::write(
            case.env.pin_path(),
            case.signer.pin_file(1, "first_run").to_string(),
        ),
        "pin",
    );
    let input = case.signed(&case.spec("a"));
    assert!(refusal(case.answer(&input)).contains("trust_missing"));
    assert!(case.stored().is_none());
}

#[test]
fn a_pin_for_another_key_refused() {
    let case = consent_case();
    case.install();
    let other = Forger::new("other");
    must(
        fs::write(
            case.env.pin_path(),
            other.pin_file(1, "first_run").to_string(),
        ),
        "pin",
    );
    let input = case.signed(&case.spec("a"));
    assert!(refusal(case.answer(&input)).contains("untrusted_key"));
    assert!(case.stored().is_none());
}

// Forged envelopes

#[test]
fn an_envelope_signed_by_an_untrusted_key_refused() {
    let case = consent_case();
    case.install();
    let forger = Forger::new("forger");
    let envelope = forger.consent(&case.spec("a"));
    let input = AnswerInput {
        signature: Some(case.store(&envelope, forger.kid())),
        ..input(Credential::Signed, "a")
    };
    assert!(refusal(case.answer(&input)).contains("untrusted_key"));
    assert!(case.stored().is_none());
}

#[test]
fn an_envelope_with_a_flipped_body_byte_refused() {
    let case = consent_case();
    case.install();
    let body = case.spec("a").body(case.signer.kid()).to_string();
    let mut parts = case.signer.parts(TYPE_CONSENT, body.as_bytes());
    parts.payload = body
        .replace("\"option\":\"a\"", "\"option\":\"b\"")
        .into_bytes();
    let input = AnswerInput {
        signature: Some(case.store(&parts.to_bytes(), case.signer.kid())),
        ..input(Credential::Signed, "b")
    };
    assert!(refusal(case.answer(&input)).contains("bad_signature"));
    assert!(case.stored().is_none());
}

#[test]
fn an_envelope_with_the_reserved_uv_presence_refused() {
    let case = consent_case();
    case.install();
    let mut body = case.spec("a").body(case.signer.kid());
    body["presence"] = json!("uv");
    let envelope = case
        .signer
        .parts(TYPE_CONSENT, body.to_string().as_bytes())
        .to_bytes();
    let input = AnswerInput {
        signature: Some(case.store(&envelope, case.signer.kid())),
        ..input(Credential::Signed, "a")
    };
    let why = refusal(case.answer(&input));
    assert!(why.contains("unsupported_version"), "{why}");
    assert!(case.stored().is_none());
}

#[test]
fn an_envelope_for_another_decision_refused() {
    let case = consent_case();
    case.install();
    let mut spec = case.spec("a");
    spec.decision_id = ulid::record_id();
    let input = case.signed(&spec);
    assert!(refusal(case.answer(&input)).contains("decision"));
    assert!(case.stored().is_none());
}

#[test]
fn an_envelope_for_another_option_refused() {
    let case = consent_case();
    case.install();
    let input = case.signed(&case.spec("b"));
    let input = AnswerInput {
        option: "a".to_owned(),
        ..input
    };
    assert!(refusal(case.answer(&input)).contains("option"));
    assert!(case.stored().is_none());
}

#[test]
fn an_envelope_over_other_question_bytes_refused() {
    let case = consent_case();
    case.install();
    let mut spec = case.spec("a");
    spec.subject_sha256 = sha256_hex(b"another question");
    let input = case.signed(&spec);
    assert!(refusal(case.answer(&input)).contains("subject"));
    assert!(case.stored().is_none());
}

#[test]
fn a_note_the_envelope_did_not_sign_refused() {
    let case = consent_case();
    case.install();
    let mut input = case.signed(&case.spec("a"));
    input.note = Some("also drop the tests".to_owned());
    assert!(refusal(case.answer(&input)).contains("note"));

    let mut spec = case.spec("a");
    spec.note_sha256 = Some(sha256_hex(b"the real note"));
    let mut input = case.signed(&spec);
    input.note = Some("a different note".to_owned());
    assert!(refusal(case.answer(&input)).contains("note"));
    input.note = None;
    assert!(refusal(case.answer(&input)).contains("note"));
    assert!(case.stored().is_none());
}

#[test]
fn a_signed_note_travels_with_the_answer() {
    let case = consent_case();
    case.install();
    let mut spec = case.spec("a");
    spec.note_sha256 = Some(sha256_hex(b"ship it"));
    let mut input = case.signed(&spec);
    input.note = Some("ship it".to_owned());
    must(case.answer(&input), "signed answer with a note");
    assert_eq!(
        case.stored().expect("answer.json").note.as_deref(),
        Some("ship it")
    );
}

#[test]
fn an_envelope_for_another_server_refused() {
    let case = consent_case();
    case.install();
    let mut spec = case.spec("a");
    spec.server_id = "srv-other".to_owned();
    let input = case.signed(&spec);
    assert!(refusal(case.answer(&input)).contains("binding_mismatch"));
    assert!(case.stored().is_none());
}

#[test]
fn an_envelope_for_another_session_refused() {
    let case = consent_case();
    case.install();
    let mut spec = case.spec("a");
    "s-other".clone_into(&mut spec.session_id);
    let input = case.signed(&spec);
    let why = refusal(case.answer(&input));
    assert!(why.contains("binding_mismatch"), "{why}");
    assert!(case.stored().is_none());
}

#[test]
fn a_goal_session_that_names_no_id_refuses_a_signed_answer() {
    let case = consent_case();
    case.install();
    let input = case.signed(&case.spec("a"));
    case.fix
        .session(&[("queue", json!(1)), ("session_id", serde_json::Value::Null)]);
    let why = refusal(case.answer(&input));
    assert!(why.contains("session"), "{why}");
    assert!(case.stored().is_none());
}

#[test]
fn an_unreadable_goal_session_refuses_a_signed_answer() {
    let case = consent_case();
    case.install();
    let input = case.signed(&case.spec("a"));
    let run = must(RunDir::open(&case.common(), true), "run dir");
    must(
        run.replace(&[], "goal-session.json", b"{ not json"),
        "a broken session file",
    );
    assert!(refusal(case.answer(&input)).contains("session"));
    assert!(case.stored().is_none());
}

#[test]
fn a_reference_that_names_another_key_or_type_refused() {
    let case = consent_case();
    case.install();
    let mut input = case.signed(&case.spec("a"));
    if let Some(signature) = input.signature.as_mut() {
        signature.kid = "0".repeat(32);
    }
    assert!(refusal(case.answer(&input)).contains("kid"));
    if let Some(signature) = input.signature.as_mut() {
        signature.kid = case.signer.kid().to_owned();
        signature.payload_type = "application/vnd.hex.input.v1+json".to_owned();
    }
    assert!(refusal(case.answer(&input)).contains("payload"));
    assert!(case.stored().is_none());
}

#[test]
fn a_missing_or_altered_stored_envelope_refused() {
    let case = consent_case();
    case.install();
    let mut altered = case.signed(&case.spec("a"));
    if let Some(signature) = altered.signature.as_mut() {
        signature.envelope_sha256 = "0".repeat(64);
    }
    assert!(refusal(case.answer(&altered)).contains("does not match"));

    let bare = consent_case();
    bare.install();
    let missing = AnswerInput {
        signature: Some(Signature {
            payload_type: TYPE_CONSENT.to_owned(),
            kid: bare.signer.kid().to_owned(),
            record_id: bare.id.clone(),
            envelope_sha256: "0".repeat(64),
        }),
        ..input(Credential::Signed, "a")
    };
    assert!(refusal(bare.answer(&missing)).contains("not stored"));
}

// The happy path

#[test]
fn a_valid_stored_envelope_is_applied_with_signature_and_origin() {
    let case = decision_case(Class::TwoWay);
    case.install();
    let input = case.signed(&case.spec("a"));
    let done = must(case.answer(&input), "signed answer");
    assert_eq!(done.state, State::Answered);
    assert_eq!(done.credential, Credential::Signed);
    assert!(!done.noop && !done.proposal);
    let stored = case.stored().expect("answer.json");
    assert_eq!(stored.credential, Credential::Signed);
    assert_eq!(stored.signature, input.signature);
    assert_eq!(stored.origin, gate_origin());
    assert_eq!(stored.option, "a");
    assert_eq!(stored.quote, None);
}

#[test]
fn a_valid_envelope_on_a_consent_record_writes_answer_json() {
    let case = consent_case();
    case.install();
    let input = case.signed(&case.spec("b"));
    must(case.answer(&input), "signed answer");
    let stored = case.stored().expect("answer.json");
    assert_eq!(stored.option, "b");
    assert_eq!(stored.credential, Credential::Signed);
    assert_eq!(stored.signature, input.signature);
    assert_eq!(stored.origin, gate_origin());
    let again = must(case.answer(&input), "replay");
    assert!(again.noop);
}

#[test]
fn a_stored_envelope_past_its_window_still_verifies() {
    let case = consent_case();
    case.install();
    let mut spec = case.spec("a");
    spec.iat = now_secs() - 86_400;
    spec.exp = spec.iat + 60;
    let input = case.signed(&spec);
    must(case.answer(&input), "stored mode ignores the window");
    assert!(case.stored().is_some());
}

// The credential table, re-asserted for the signed seam

#[test]
fn paired_on_a_one_way_record_is_refused_and_link_is_a_proposal() {
    let case = consent_case();
    case.install();
    let paired = input(Credential::Paired, "a");
    assert!(refusal(case.answer(&paired)).contains("paired"));
    let link = input(Credential::Link, "a");
    assert!(refusal(case.answer(&link)).contains("link"));
    assert!(case.stored().is_none());

    let two = decision_case(Class::TwoWay);
    two.install();
    let proposed = must(two.answer(&input(Credential::Link, "a")), "proposal");
    assert!(proposed.proposal);
    assert_eq!(proposed.state, State::Parked);
    assert!(two.stored().is_none());
    let view = must(store::read_all(&two.common()), "queue")
        .into_iter()
        .next()
        .expect("record");
    assert!(
        view.events
            .iter()
            .any(|event| event.kind == EventKind::Proposal)
    );
}

#[test]
fn a_signed_input_without_a_signature_is_refused() {
    let case = consent_case();
    case.install();
    let why = refusal(case.answer(&input(Credential::Signed, "a")));
    assert!(why.contains("names its envelope"), "{why}");
}

// The consent kind

#[test]
fn a_consent_record_offers_exactly_a_and_b_and_is_one_way() {
    let mut question = consent_question(&ulid::record_id());
    assert!(question.validate().is_ok());
    question.options.push(QuestionOption {
        key: "c".to_owned(),
        label: "Defer".to_owned(),
        consequence: String::new(),
        value: None,
    });
    assert!(question.validate().is_err());

    let mut two_way = consent_question(&ulid::record_id());
    two_way.class = Class::TwoWay;
    assert!(two_way.validate().is_err());

    let mut bare = consent_question(&ulid::record_id());
    bare.artifact = None;
    assert!(bare.validate().is_err());

    let case = consent_case();
    case.install();
    let input = case.signed(&case.spec("a"));
    let unknown = AnswerInput {
        option: "c".to_owned(),
        ..input
    };
    assert!(refusal(case.answer(&unknown)).contains("no option"));
}
