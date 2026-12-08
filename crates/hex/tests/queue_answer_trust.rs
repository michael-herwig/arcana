//! Where an answer releases a `one_way` record, its proof is re-run: the turn
//! witness for a `typed` answer, the envelope against the pin for a `signed`
//! one. The `witnessed` flag inside `answer.json` is never the proof, so a
//! hand-written file releases nothing.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use common::loopfix::{LoopFix, STAMP, sample_answer, sample_question};
use hex::console::paths;
use hex::queue::answer::{AnswerInput, TrustFiles, answer_in};
use hex::queue::fold;
use hex::queue::store;
use hex::queue::types::{
    Answer, Blocks, Class, Credential, Folded, Origin, SCHEMA_VERSION, Signature, State, Surface,
};
use hex::rundir::RunDir;
use hex::ulid;
use hex_testkit::gate::{ConsentSpec, Forger, GateEnv, TYPE_CONSENT, sha256_hex};
use serde_json::{Value, json};

const SESSION: &str = "s-1";
const AFTER: &str = "2026-12-02T00:00:00Z";
const SERVER: &str = "srv-1";
const EPOCH: &str = "01JEPOCH";

fn must<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

static NULL: Value = Value::Null;

/// `value[key]`, or null.
fn field<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or(&NULL)
}

/// What a `hex` run printed.
struct Ran {
    code: Option<i32>,
    json: Value,
}

/// A repository with goal session `s-1` and one `one_way` record that blocks
/// `package.json`, a loop branch that changes it, and a trusted signer.
struct Case {
    fix: LoopFix,
    gate: GateEnv,
    signer: Forger,
    id: String,
}

fn case() -> Case {
    let fix = LoopFix::new();
    fix.session(&[("queue", json!(1))]);
    let mut question = sample_question(&ulid::record_id());
    question.class = Class::OneWay;
    question.blocks = Blocks {
        paths: vec!["package.json".to_owned()],
        ..Blocks::default()
    };
    fix.write_question(&question);
    let case = Case {
        fix,
        gate: must(GateEnv::new(), "a gate env"),
        signer: Forger::new("signer"),
        id: question.id,
    };
    case.commit_on_branch();
    case
}

impl Case {
    fn common(&self) -> PathBuf {
        self.fix.common_dir()
    }

    fn tail(&self) -> &str {
        self.id.get(self.id.len() - 6..).unwrap_or(&self.id)
    }

    /// The words a human types to pick option `a`.
    fn quote(&self) -> String {
        format!("go with a for {}", self.tail())
    }

    /// Branch `hex/x` from `main` with a `package.json` commit that carries
    /// this record's trailer.
    fn commit_on_branch(&self) {
        self.fix.git(&["checkout", "-q", "-b", "hex/x", "main"]);
        must(
            fs::write(self.fix.root().join("package.json"), "{}\n"),
            "package.json",
        );
        self.fix.git(&["add", "-A"]);
        let trailer = format!("Hex-Decided: {}", self.id);
        self.fix.git(&[
            "commit",
            "-q",
            "-m",
            "work in package.json",
            "--trailer",
            &trailer,
        ]);
        self.fix.git(&["checkout", "-q", "main"]);
    }

    /// Runs `hex <args> --json` in the repository with the gate's state and
    /// config directories as the user's.
    fn hex(&self, args: &[&str]) -> Ran {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
        command
            .args(args)
            .arg("--json")
            .current_dir(self.fix.root())
            .env_clear();
        self.gate.apply(&mut command);
        let output = must(
            command
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", self.gate.root().join(".gitconfig"))
                .env("LC_ALL", "C")
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .output(),
            "hex starts",
        );
        Ran {
            code: output.status.code(),
            json: serde_json::from_slice(&output.stdout).unwrap_or(Value::Null),
        }
    }

    /// Writes one witness file the way the console does.
    fn witness(&self, session: &str, text: &str) {
        let dir = paths::witness_dir(&self.common());
        must(fs::create_dir_all(&dir), "witness dir");
        let record = json!({
            "schema_version": 1, "session_id": session, "kind": "prompt",
            "id": "p1", "at": AFTER, "text": text,
        });
        let file = dir.join(format!("{}.json", ulid::next()));
        must(fs::write(&file, format!("{record}\n")), "witness file");
    }

    fn clear_witness(&self) {
        must(
            fs::remove_dir_all(paths::witness_dir(&self.common())),
            "witness dir removed",
        );
    }

    /// The record as the queue folds it with the gate's files.
    fn view(&self) -> Folded {
        let files = TrustFiles::new(self.gate.trust_path(), self.gate.pin_path());
        let queue = must(store::read_queue_with(&self.common(), Some(&files)), "read");
        let queue = queue.unwrap_or_else(|| panic!("the queue exists"));
        let views = must(fold::fold_all(&queue.records, &fold::now()), "fold");
        let found = views.into_iter().find(|view| view.question.id == self.id);
        found.unwrap_or_else(|| panic!("record {} is in the queue", self.id))
    }

    fn files(&self) -> TrustFiles {
        TrustFiles::new(self.gate.trust_path(), self.gate.pin_path())
    }

    /// A hand-written typed answer that claims to be witnessed.
    fn forged_typed(&self, quote: &str) {
        let mut answer = sample_answer(&self.id, "a");
        answer.quote = Some(quote.to_owned());
        answer.witnessed = Some(true);
        self.fix.write_answer(&answer);
    }

    fn question_bytes(&self) -> Vec<u8> {
        let path = self
            .common()
            .join("hex/queue")
            .join(&self.id)
            .join("question.json");
        must(fs::read(path), "question.json")
    }

    fn spec(&self) -> ConsentSpec {
        let mut spec = ConsentSpec::new("C01", &self.id, "a");
        spec.subject_sha256 = sha256_hex(&self.question_bytes());
        SERVER.clone_into(&mut spec.server_id);
        EPOCH.clone_into(&mut spec.epoch);
        SESSION.clone_into(&mut spec.session_id);
        spec
    }

    /// A typed answer to `option` quoting the words that pick it, from the CLI.
    fn typed(&self, option: &str) -> AnswerInput {
        AnswerInput {
            option: option.to_owned(),
            note: None,
            credential: Credential::Typed,
            quote: Some(self.quote_for(option)),
            signature: None,
            origin: Origin {
                surface: Surface::Cli,
                server_id: None,
                epoch: None,
            },
        }
    }

    /// The words a human types to pick `option`.
    fn quote_for(&self, option: &str) -> String {
        format!("go with {option} for {}", self.tail())
    }

    /// The names of the files in the record's directory.
    fn record_files(&self) -> Vec<String> {
        let dir = self.common().join("hex/queue").join(&self.id);
        let mut names: Vec<String> = must(fs::read_dir(dir), "record dir")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// The `answer.json` of the record as the files say.
    fn standing(&self) -> Answer {
        let queue = must(store::read_queue_with(&self.common(), None), "read");
        let stored = queue
            .unwrap_or_default()
            .records
            .into_iter()
            .find(|stored| stored.question.id == self.id);
        stored
            .and_then(|stored| stored.answer)
            .unwrap_or_else(|| panic!("record {} holds an answer", self.id))
    }

    /// Stores `envelope` under `hex/consent/` and returns its reference.
    fn store(&self, envelope: &[u8], kid: &str) -> Signature {
        let run = must(RunDir::open(&self.common(), true), "run dir");
        must(
            run.replace(&["consent"], &format!("{}.json", self.id), envelope),
            "envelope",
        );
        self.reference(envelope, kid)
    }

    fn reference(&self, envelope: &[u8], kid: &str) -> Signature {
        Signature {
            payload_type: TYPE_CONSENT.to_owned(),
            kid: kid.to_owned(),
            record_id: self.id.clone(),
            envelope_sha256: sha256_hex(envelope),
        }
    }

    /// A hand-written signed answer that claims to be verified.
    fn forged_signed(&self, signature: Signature) {
        let answer = Answer {
            schema_version: SCHEMA_VERSION,
            decision: self.id.clone(),
            option: "a".to_owned(),
            note: None,
            credential: Credential::Signed,
            quote: None,
            corroborated: None,
            witnessed: Some(true),
            signature: Some(signature),
            origin: gate_origin(),
            answered_at: STAMP.to_owned(),
        };
        self.fix.write_answer(&answer);
    }

    /// `queue apply` refuses: nothing is released and the record stays open.
    fn assert_apply_refused(&self, what: &str) {
        let run = self.hex(&["queue", "apply", &self.id]);
        assert_eq!(run.code, Some(1), "{what}: {}", run.json);
        assert_ne!(self.view().state, State::Applied, "{what}");
        assert_eq!(self.view().state, State::Parked, "{what}");
    }

    /// `queue check --range` stays blocked on this record.
    fn assert_check_blocked(&self, what: &str) {
        let run = self.hex(&["queue", "check", "--range", "main..hex/x"]);
        assert_eq!(run.code, Some(1), "{what}: {}", run.json);
        assert_eq!(field(&run.json, "blocked"), &json!(true), "{what}");
        let ids: Vec<&str> = field(&run.json, "blocking")
            .as_array()
            .map_or_default(|items| {
                items
                    .iter()
                    .filter_map(|item| field(item, "id").as_str())
                    .collect()
            });
        assert!(ids.contains(&self.id.as_str()), "{what}: {ids:?}");
    }

    /// `queue apply` releases the record and the range passes.
    fn assert_released(&self, what: &str) {
        let run = self.hex(&["queue", "apply", &self.id]);
        assert_eq!(run.code, Some(0), "{what}: {}", run.json);
        assert_eq!(self.view().state, State::Applied, "{what}");
        let check = self.hex(&["queue", "check", "--range", "main..hex/x"]);
        assert_eq!(check.code, Some(0), "{what}: {}", check.json);
        assert_eq!(field(&check.json, "blocked"), &json!(false), "{what}");
    }
}

fn gate_origin() -> Origin {
    Origin {
        surface: Surface::Gate,
        server_id: Some(SERVER.to_owned()),
        epoch: Some(EPOCH.to_owned()),
    }
}

fn signed_input(signature: Signature) -> AnswerInput {
    AnswerInput {
        option: "a".to_owned(),
        note: None,
        credential: Credential::Signed,
        quote: None,
        signature: Some(signature),
        origin: gate_origin(),
    }
}

// Typed

#[test]
fn a_hand_written_witnessed_flag_does_not_release_a_one_way_record() {
    let case = case();
    case.forged_typed(&case.quote());
    let view = case.view();
    assert_eq!(view.state, State::Parked);
    assert!(view.answer.is_none());
    assert!(
        view.notes.iter().any(|note| note.contains("not_witnessed")),
        "{:?}",
        view.notes
    );
    case.assert_apply_refused("a flag with no witness file");
    case.assert_check_blocked("a flag with no witness file");
}

#[test]
fn the_same_answer_written_by_queue_answer_after_a_witnessed_turn_releases() {
    let case = case();
    case.witness(SESSION, &case.quote());
    let quote = case.quote();
    let run = case.hex(&[
        "queue", "answer", &case.id, "--option", "a", "--quote", &quote,
    ]);
    assert_eq!(run.code, Some(0), "{}", run.json);
    assert_eq!(case.view().state, State::Answered);
    case.assert_released("a witnessed typed answer");
}

#[test]
fn a_witnessed_phrase_that_names_no_decision_releases_nothing() {
    let case = case();
    case.witness(SESSION, "go ahead");
    case.forged_typed("go ahead");
    assert_eq!(case.view().state, State::Parked);
    case.assert_apply_refused("a quote of any witnessed turn");
}

#[test]
fn a_hand_written_answer_whose_quote_only_a_machine_turn_holds_releases_nothing() {
    let case = case();
    case.witness(
        SESSION,
        &format!("<task-notification>{}</task-notification>", case.quote()),
    );
    case.forged_typed(&case.quote());
    assert_eq!(case.view().state, State::Parked);
    case.assert_apply_refused("a machine turn");
}

#[test]
fn a_witness_swept_before_the_release_returns_the_record_to_parked_until_the_words_are_typed_again()
{
    let case = case();
    case.witness(SESSION, &case.quote());
    let quote = case.quote();
    let answer = [
        "queue", "answer", &case.id, "--option", "a", "--quote", &quote,
    ];
    assert_eq!(case.hex(&answer).code, Some(0));
    assert_eq!(case.view().state, State::Answered);

    case.clear_witness();
    assert_eq!(case.view().state, State::Parked);
    case.assert_apply_refused("after the sweep");

    // The standing answer is the same words: a fresh witnessed turn restores it.
    case.witness(SESSION, &case.quote());
    assert_eq!(case.view().state, State::Answered);
    case.assert_released("after the words were typed again");
}

// Signed

#[test]
fn a_hand_written_signed_answer_without_its_envelope_releases_nothing() {
    let case = case();
    case.gate_installed();
    let envelope = case.signer.consent(&case.spec());
    case.forged_signed(case.reference(&envelope, case.signer.kid()));
    assert_eq!(case.view().state, State::Parked);
    case.assert_apply_refused("a flag with no envelope");
    case.assert_check_blocked("a flag with no envelope");
}

#[test]
fn a_hand_written_signed_answer_with_a_forged_envelope_releases_nothing() {
    let case = case();
    case.gate_installed();
    let forger = Forger::new("forger");
    let envelope = forger.consent(&case.spec());
    case.forged_signed(case.store(&envelope, forger.kid()));
    assert_eq!(case.view().state, State::Parked);
    case.assert_apply_refused("an untrusted key");
}

#[test]
fn a_signed_answer_for_another_option_than_its_envelope_releases_nothing() {
    let case = case();
    case.gate_installed();
    let mut spec = case.spec();
    spec.option = "b".to_owned();
    let envelope = case.signer.consent(&spec);
    case.forged_signed(case.store(&envelope, case.signer.kid()));
    assert_eq!(case.view().state, State::Parked);
    case.assert_apply_refused("an envelope that signs b");
}

#[test]
fn a_signed_answer_is_refused_without_the_pin() {
    let case = case();
    case.gate_installed();
    let envelope = case.signer.consent(&case.spec());
    let reference = case.store(&envelope, case.signer.kid());
    must(
        answer_in(
            &case.common(),
            &case.id,
            &signed_input(reference),
            &case.files(),
        ),
        "answered while the pin held",
    );
    assert_eq!(case.view().state, State::Answered);
    must(fs::remove_file(case.gate.pin_path()), "pin removed");
    assert_eq!(case.view().state, State::Parked);
    case.assert_apply_refused("the pin is gone");
}

#[test]
fn a_signed_answer_with_a_stored_verifying_envelope_releases() {
    let case = case();
    case.gate_installed();
    let envelope = case.signer.consent(&case.spec());
    let reference = case.store(&envelope, case.signer.kid());
    let done = must(
        answer_in(
            &case.common(),
            &case.id,
            &signed_input(reference),
            &case.files(),
        ),
        "signed answer",
    );
    assert_eq!(done.state, State::Answered);
    assert_eq!(done.witnessed, Some(true));
    assert_eq!(case.view().state, State::Answered);
    case.assert_released("a verifying envelope");
}

#[test]
fn a_signed_answer_stops_releasing_when_the_goal_session_changes() {
    let case = case();
    case.gate_installed();
    let envelope = case.signer.consent(&case.spec());
    let reference = case.store(&envelope, case.signer.kid());
    must(
        answer_in(
            &case.common(),
            &case.id,
            &signed_input(reference),
            &case.files(),
        ),
        "signed answer",
    );
    assert_eq!(case.view().state, State::Answered);

    case.fix
        .session(&[("queue", json!(1)), ("session_id", json!("s-2"))]);
    assert_eq!(case.view().state, State::Parked);
    case.assert_apply_refused("the goal session changed");
    case.assert_check_blocked("the goal session changed");
}

#[test]
fn a_goal_session_without_an_id_releases_no_signed_answer() {
    let case = case();
    case.gate_installed();
    let envelope = case.signer.consent(&case.spec());
    let reference = case.store(&envelope, case.signer.kid());
    must(
        answer_in(
            &case.common(),
            &case.id,
            &signed_input(reference),
            &case.files(),
        ),
        "signed answer",
    );
    case.fix
        .session(&[("queue", json!(1)), ("session_id", Value::Null)]);
    assert_eq!(case.view().state, State::Parked);
    case.assert_apply_refused("no session id to bind to");
}

// Reopened decisions

#[test]
fn a_decision_folded_back_to_parked_takes_a_different_fresh_answer() {
    let case = case();
    case.witness(SESSION, &case.quote_for("a"));
    must(
        answer_in(&case.common(), &case.id, &case.typed("a"), &case.files()),
        "first answer",
    );
    assert_eq!(case.view().state, State::Answered);
    case.clear_witness();
    assert_eq!(case.view().state, State::Parked);

    case.witness(SESSION, &case.quote_for("b"));
    let done = must(
        answer_in(&case.common(), &case.id, &case.typed("b"), &case.files()),
        "a fresh answer to a reopened decision",
    );
    assert!(!done.noop);
    assert_eq!(done.state, State::Answered);
    assert_eq!(case.standing().option, "b");
    assert_eq!(case.view().state, State::Answered);
    assert!(
        case.record_files()
            .iter()
            .any(|name| name.starts_with("answer.superseded")),
        "{:?}",
        case.record_files()
    );
}

#[test]
fn a_decision_folded_back_to_parked_does_not_take_the_same_words_as_a_noop() {
    let case = case();
    let quote = case.quote();
    case.witness(SESSION, &quote);
    must(
        answer_in(&case.common(), &case.id, &case.typed("a"), &case.files()),
        "first answer",
    );
    case.clear_witness();
    assert_eq!(case.view().state, State::Parked);

    // Nothing witnesses the words yet: the answer is refused and the old one stands.
    let refused = answer_in(&case.common(), &case.id, &case.typed("a"), &case.files());
    assert!(refused.is_err(), "{refused:?}");

    case.witness(SESSION, &quote);
    // The witness brings the standing answer back, so the same words are a no-op again.
    let done = must(
        answer_in(&case.common(), &case.id, &case.typed("a"), &case.files()),
        "the same words, witnessed again",
    );
    assert!(done.noop);
    assert_eq!(done.state, State::Answered);
    case.assert_released("the words were typed again");
}

#[test]
fn a_released_answer_still_refuses_a_different_one() {
    let case = case();
    case.witness(SESSION, &case.quote_for("a"));
    case.witness(SESSION, &case.quote_for("b"));
    must(
        answer_in(&case.common(), &case.id, &case.typed("a"), &case.files()),
        "first answer",
    );
    let why = match answer_in(&case.common(), &case.id, &case.typed("b"), &case.files()) {
        Err(error) => error.to_string(),
        Ok(done) => panic!("a second answer was accepted: {done:?}"),
    };
    assert!(why.contains("already has a different answer"), "{why}");
    assert_eq!(case.standing().option, "a");
    assert!(
        !case
            .record_files()
            .iter()
            .any(|name| name.starts_with("answer.superseded"))
    );
}

#[test]
fn a_signed_answer_parked_by_a_session_change_takes_a_fresh_envelope() {
    let case = case();
    case.gate_installed();
    let envelope = case.signer.consent(&case.spec());
    let reference = case.store(&envelope, case.signer.kid());
    must(
        answer_in(
            &case.common(),
            &case.id,
            &signed_input(reference),
            &case.files(),
        ),
        "signed answer",
    );
    case.fix
        .session(&[("queue", json!(1)), ("session_id", json!("s-2"))]);
    assert_eq!(case.view().state, State::Parked);

    let mut spec = case.spec();
    "s-2".clone_into(&mut spec.session_id);
    let fresh = case.store(&case.signer.consent(&spec), case.signer.kid());
    let done = must(
        answer_in(
            &case.common(),
            &case.id,
            &signed_input(fresh),
            &case.files(),
        ),
        "a fresh envelope for the new session",
    );
    assert!(!done.noop);
    assert_eq!(case.view().state, State::Answered);
}

impl Case {
    /// Trust file and pin for the signer in the gate's directories.
    fn gate_installed(&self) {
        must(self.signer.install(&self.gate), "trust and pin");
    }
}
