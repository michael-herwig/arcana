//! Contract tests for `queue::answer` and `hex queue answer`: credentials,
//! the typed quote check, replay, corroboration, the turn witness and the
//! first-writer-wins race.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use common::loopfix::{LoopFix, sample_event, sample_question};
use hex::console::paths;
use hex::queue::answer::{AnswerError, AnswerInput, Answered, answer, answer_with};
use hex::queue::fold;
use hex::queue::store;
use hex::queue::types::{Answer, Class, Credential, EventKind, Origin, Signature, State, Surface};
use hex::rundir::RunDir;
use hex::ulid;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// A run of the built binary: the exit code and the parsed stdout.
struct Ran {
    code: Option<i32>,
    json: Value,
}

/// A repository with a goal session `s-1`, one record of `class` and a
/// private home for the transcript lookup.
struct Case {
    fix: LoopFix,
    home: tempfile::TempDir,
    id: String,
}

fn case(class: Class) -> Case {
    let fix = LoopFix::new();
    fix.session(&[("queue", json!(1))]);
    let mut question = sample_question(&ulid::record_id());
    question.class = class;
    fix.write_question(&question);
    Case {
        fix,
        home: must(tempfile::tempdir(), "a temp home"),
        id: question.id,
    }
}

fn must<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

impl Case {
    fn common(&self) -> PathBuf {
        self.fix.common_dir()
    }

    fn tail(&self) -> &str {
        self.id.get(self.id.len() - 6..).unwrap_or(&self.id)
    }

    /// A quote that names the record and the option `key`.
    fn quote(&self, key: &str) -> String {
        format!("go with {key} for {}", self.tail())
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
        command
            .args(args)
            .arg("--json")
            .current_dir(self.fix.root())
            .env_clear()
            .env("HOME", self.home.path())
            .env("CLAUDE_CONFIG_DIR", self.home.path().join(".claude"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.home.path().join(".gitconfig"))
            .env("LC_ALL", "C")
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn answer_args<'a>(&'a self, option: &'a str, quote: &'a str) -> Vec<&'a str> {
        vec![
            "queue", "answer", &self.id, "--option", option, "--quote", quote,
        ]
    }

    fn run(&self, args: &[&str]) -> Ran {
        ran(&must(self.command(args).output(), "hex starts"))
    }

    fn typed(&self, option: &str) -> Ran {
        let quote = self.quote(option);
        self.run(&self.answer_args(option, &quote))
    }

    fn spawn(&self, option: &str) -> Child {
        let quote = self.quote(option);
        must(
            self.command(&self.answer_args(option, &quote)).spawn(),
            "hex starts",
        )
    }

    fn stored_answer(&self) -> Option<Answer> {
        must(store::read_all(&self.common()), "queue reads")
            .into_iter()
            .find(|stored| stored.question.id == self.id)
            .and_then(|stored| stored.answer)
    }

    fn view(&self) -> hex::queue::types::Folded {
        let records = must(store::read_all(&self.common()), "queue reads");
        let views = must(fold::fold_all(&records, &fold::now()), "fold");
        let found = views.into_iter().find(|view| view.question.id == self.id);
        found.unwrap_or_else(|| panic!("record {} is in the queue", self.id))
    }

    /// Writes one witness file for `session` the way the console does.
    fn witness(&self, session: &str, at: &str, text: &str) {
        let dir = paths::witness_dir(&self.common());
        must(fs::create_dir_all(&dir), "witness dir");
        let record = json!({
            "schema_version": 1, "session_id": session, "kind": "prompt",
            "id": "p1", "at": at, "text": text,
        });
        let file = dir.join(format!("{}.json", ulid::next()));
        must(fs::write(file, record.to_string()), "witness file");
    }

    /// Writes the Claude Code transcript of session `s-1`.
    fn transcript(&self, lines: &[Value]) {
        let dir = self.home.path().join(".claude/projects/-repo");
        must(fs::create_dir_all(&dir), "projects dir");
        let text: Vec<String> = lines.iter().map(Value::to_string).collect();
        must(
            fs::write(dir.join("s-1.jsonl"), text.join("\n")),
            "transcript",
        );
    }

    /// Stores a consent envelope under `hex/consent/` and returns its reference.
    fn envelope(&self, bytes: &[u8]) -> Signature {
        let run = must(RunDir::open(&self.common(), true), "run dir");
        must(
            run.publish(&["consent"], &format!("{}.json", self.id), bytes),
            "envelope",
        );
        self.signature(bytes)
    }

    fn signature(&self, bytes: &[u8]) -> Signature {
        let digest = Sha256::digest(bytes);
        Signature {
            payload_type: "application/vnd.hex.consent.v1+json".to_owned(),
            kid: "k1".to_owned(),
            record_id: self.id.clone(),
            envelope_sha256: digest
                .iter()
                .fold(String::new(), |text, byte| format!("{text}{byte:02x}")),
        }
    }

    fn typed_input(&self, option: &str) -> AnswerInput {
        AnswerInput {
            quote: Some(self.quote(option)),
            origin: Origin {
                surface: Surface::Cli,
                server_id: None,
                epoch: None,
            },
            ..input(Credential::Typed)
        }
    }
}

fn ran(output: &Output) -> Ran {
    Ran {
        code: output.status.code(),
        json: serde_json::from_slice(&output.stdout).unwrap_or(Value::Null),
    }
}

fn input(credential: Credential) -> AnswerInput {
    AnswerInput {
        option: "a".to_owned(),
        note: None,
        credential,
        quote: None,
        signature: None,
        origin: Origin {
            surface: Surface::Console,
            server_id: Some("srv".to_owned()),
            epoch: None,
        },
    }
}

fn refused(result: Result<Answered, AnswerError>) -> AnswerError {
    match result {
        Err(error) => error,
        Ok(done) => panic!("the answer was accepted: {done:?}"),
    }
}

const AFTER: &str = "2026-12-02T00:00:00Z";
const BEFORE: &str = "2026-11-30T00:00:00Z";

#[test]
fn a_typed_answer_on_a_two_way_record_writes_answer_json() {
    let case = case(Class::TwoWay);
    let run = case.typed("b");
    assert_eq!(run.code, Some(0), "{}", run.json);
    assert_eq!(run.json["ok"], json!(true));
    assert_eq!(run.json["id"], json!(case.id));
    assert_eq!(run.json["state"], json!("answered"));
    assert_eq!(run.json["credential"], json!("typed"));
    assert_eq!(run.json["noop"], json!(false));
    let stored = case.stored_answer().expect("answer.json");
    assert_eq!(stored.option, "b");
    assert_eq!(stored.credential, Credential::Typed);
    assert_eq!(stored.quote, Some(case.quote("b")));
    assert_eq!(stored.origin.surface, Surface::Cli);
}

#[test]
fn the_last_six_characters_of_the_id_name_the_record() {
    let case = case(Class::TwoWay);
    let quote = case.quote("a");
    let run = case.run(&[
        "queue",
        "answer",
        case.tail(),
        "--option",
        "a",
        "--quote",
        &quote,
        "--note",
        "kept",
    ]);
    assert_eq!(run.code, Some(0), "{}", run.json);
    assert_eq!(
        case.stored_answer().expect("answer").note.as_deref(),
        Some("kept")
    );
}

#[test]
fn a_blank_or_over_long_quote_is_refused() {
    let case = case(Class::OneWay);
    for quote in [" ".to_owned(), "x".repeat(501)] {
        let run = case.run(&case.answer_args("a", &quote));
        assert_eq!(run.code, Some(1), "{quote}: {}", run.json);
        assert_eq!(run.json["ok"], json!(false));
    }
    assert!(case.stored_answer().is_none());
}

#[test]
fn a_quote_need_not_name_the_record_or_the_option() {
    let case = case(Class::OneWay);
    case.witness("s-1", AFTER, "yes, go left");
    let run = case.run(&case.answer_args("a", "go left"));
    assert_eq!(run.code, Some(0), "{}", run.json);
    assert_eq!(run.json["witnessed"], json!(true));
}

#[test]
fn the_option_label_stands_in_for_its_key() {
    let case = case(Class::TwoWay);
    let quote = format!("{} left it is", case.tail());
    let run = case.run(&case.answer_args("a", &quote));
    assert_eq!(run.code, Some(0), "{}", run.json);
}

#[test]
fn an_unknown_option_and_a_credential_flag_are_refused() {
    let case = case(Class::TwoWay);
    let run = case.typed("z");
    assert_eq!(run.code, Some(1), "{}", run.json);
    let quote = case.quote("a");
    let mut args = case.answer_args("a", &quote);
    args.extend(["--credential", "paired"]);
    let run = case.run(&args);
    assert_ne!(run.code, Some(0));
    assert!(case.stored_answer().is_none());
}

#[test]
fn a_typed_answer_without_a_quote_is_refused_in_process() {
    let case = case(Class::TwoWay);
    let input = input(Credential::Typed);
    assert!(matches!(
        refused(answer(&case.common(), &case.id, &input)),
        AnswerError::Refused { .. }
    ));
    assert!(case.stored_answer().is_none());
}

#[test]
fn replaying_the_same_answer_is_a_noop_and_another_option_is_refused() {
    let case = case(Class::TwoWay);
    assert_eq!(case.typed("a").code, Some(0));
    let before = fs::read(
        case.common()
            .join("hex/queue")
            .join(&case.id)
            .join("answer.json"),
    )
    .expect("answer.json");
    let again = case.typed("a");
    assert_eq!(again.code, Some(0), "{}", again.json);
    assert_eq!(again.json["noop"], json!(true));
    let other = case.typed("b");
    assert_eq!(other.code, Some(1), "{}", other.json);
    let after = fs::read(
        case.common()
            .join("hex/queue")
            .join(&case.id)
            .join("answer.json"),
    )
    .expect("answer.json");
    assert_eq!(before, after);
}

#[test]
fn a_withdrawn_record_takes_no_answer() {
    let case = case(Class::TwoWay);
    case.fix
        .append_event(&sample_event(&case.id, EventKind::Withdrawn, json!({})));
    let run = case.typed("a");
    assert_eq!(run.code, Some(1), "{}", run.json);
    assert!(case.stored_answer().is_none());
}

#[test]
fn a_link_answer_on_a_two_way_record_writes_a_proposal_and_no_answer() {
    let case = case(Class::TwoWay);
    let done = answer(&case.common(), &case.id, &input(Credential::Link)).expect("proposal");
    assert!(done.proposal);
    assert!(!done.noop);
    assert!(case.stored_answer().is_none());
    let view = case.view();
    assert_eq!(view.proposals.len(), 1);
    assert_eq!(view.proposals[0].data["credential"], json!("link"));
    assert_eq!(view.proposals[0].data["option"], json!("a"));
    assert_ne!(view.state, State::Answered);
}

#[test]
fn a_link_answer_on_a_one_way_record_is_refused() {
    let case = case(Class::OneWay);
    let error = refused(answer(&case.common(), &case.id, &input(Credential::Link)));
    assert!(matches!(error, AnswerError::Refused { .. }));
    assert_eq!(case.view().proposals.len(), 0);
    assert_eq!(case.view().state, State::Parked);
}

#[test]
fn a_paired_answer_counts_on_two_way_and_is_refused_on_one_way() {
    let two = case(Class::TwoWay);
    let done = answer(&two.common(), &two.id, &input(Credential::Paired)).expect("paired");
    assert_eq!(done.state, State::Answered);
    assert_eq!(
        two.stored_answer().expect("answer").credential,
        Credential::Paired
    );

    let one = case(Class::OneWay);
    refused(answer(&one.common(), &one.id, &input(Credential::Paired)));
    assert!(one.stored_answer().is_none());
    assert_eq!(one.view().state, State::Parked);
}

#[test]
fn a_signed_answer_fails_closed_without_a_verifier() {
    let case = case(Class::OneWay);
    let mut input = input(Credential::Signed);
    refused(answer(&case.common(), &case.id, &input));
    input.signature = Some(case.envelope(b"envelope"));
    refused(answer(&case.common(), &case.id, &input));
    assert!(case.stored_answer().is_none());
    assert_eq!(case.view().state, State::Parked);
}

#[test]
fn a_signed_answer_needs_its_envelope_on_disk_and_a_verdict_of_ok() {
    let case = case(Class::TwoWay);
    let ok = |_: &Signature, _: &[u8]| Ok(());
    let mut input = input(Credential::Signed);

    refused(answer_with(&case.common(), &case.id, &input, &ok));
    input.signature = Some(case.signature(b"envelope"));
    refused(answer_with(&case.common(), &case.id, &input, &ok));

    let reference = case.envelope(b"envelope");
    input.signature = Some(Signature {
        envelope_sha256: "0".repeat(64),
        ..reference.clone()
    });
    refused(answer_with(&case.common(), &case.id, &input, &ok));

    input.signature = Some(reference.clone());
    let no = |_: &Signature, _: &[u8]| Err("bad signature".to_owned());
    refused(answer_with(&case.common(), &case.id, &input, &no));
    assert!(case.stored_answer().is_none());

    let done = answer_with(&case.common(), &case.id, &input, &ok).expect("signed");
    assert_eq!(done.state, State::Answered);
    let stored = case.stored_answer().expect("answer.json");
    assert_eq!(stored.signature, Some(reference));
    assert!(
        case.common()
            .join("hex/consent")
            .join(format!("{}.json", case.id))
            .is_file()
    );
}

#[test]
fn the_fold_ignores_a_one_way_answer_that_is_not_typed_with_a_quote() {
    let case = case(Class::OneWay);
    let mut bare = common::loopfix::sample_answer(&case.id, "a");
    bare.credential = Credential::Paired;
    bare.quote = None;
    case.fix.write_answer(&bare);
    let view = case.view();
    assert_eq!(view.state, State::Parked);
    assert!(view.answer.is_none());
    assert!(
        view.notes
            .iter()
            .any(|note| note.starts_with("rejected_answer"))
    );
}

#[test]
fn corroboration_reads_the_session_transcript() {
    let said = |text: &str, at: &str| json!({"type": "user", "timestamp": at, "message": {"role": "user", "content": text}});

    let seen = case(Class::TwoWay);
    seen.transcript(&[said(&format!("ok. {}", seen.quote("a")), AFTER)]);
    let run = seen.typed("a");
    assert_eq!(run.json["corroborated"], json!(true), "{}", run.json);
    assert_eq!(
        seen.stored_answer().expect("answer").corroborated,
        Some(true)
    );

    let unseen = case(Class::TwoWay);
    unseen.transcript(&[
        said("something else", AFTER),
        said(&unseen.quote("a"), BEFORE),
        json!({"type": "assistant", "timestamp": AFTER,
            "message": {"role": "assistant", "content": unseen.quote("a")}}),
    ]);
    let run = unseen.typed("a");
    assert_eq!(run.code, Some(0), "false is never a refusal: {}", run.json);
    assert_eq!(run.json["corroborated"], json!(false));
    assert_eq!(
        unseen.stored_answer().expect("answer").corroborated,
        Some(false)
    );

    let blocks = case(Class::TwoWay);
    blocks.transcript(&[json!({"type": "user", "timestamp": AFTER, "message": {
        "role": "user", "content": [{"type": "text", "text": blocks.quote("a")}]}})]);
    assert_eq!(blocks.typed("a").json["corroborated"], json!(true));

    let none = case(Class::TwoWay);
    assert_eq!(none.typed("a").code, Some(0));
    assert_eq!(none.stored_answer().expect("answer").corroborated, None);
}

#[test]
fn a_one_way_quote_missing_from_the_witness_is_refused() {
    let case = case(Class::OneWay);
    case.witness("s-1", AFTER, "something the human said");
    let run = case.typed("a");
    assert_eq!(run.code, Some(1), "{}", run.json);
    assert_eq!(run.json["reason"], json!("not_witnessed"));
    assert!(case.stored_answer().is_none());
    assert!(matches!(
        refused(answer(&case.common(), &case.id, &case.typed_input("a"))),
        AnswerError::NotWitnessed(_)
    ));
}

#[test]
fn a_witnessed_turn_before_the_record_does_not_count() {
    let case = case(Class::OneWay);
    case.witness("s-1", BEFORE, &case.quote("a"));
    case.witness("s-1", AFTER, "something else");
    let run = case.typed("a");
    assert_eq!(run.code, Some(1), "{}", run.json);
    assert_eq!(run.json["reason"], json!("not_witnessed"));
}

#[test]
fn the_transcript_stands_in_for_a_turn_that_holds_no_quote() {
    let case = case(Class::OneWay);
    case.witness("s-1", AFTER, "something else");
    case.transcript(&[json!({"type": "user", "timestamp": AFTER,
        "message": {"role": "user", "content": case.quote("a")}})]);
    let run = case.typed("a");
    assert_eq!(run.code, Some(0), "{}", run.json);
    assert_eq!(run.json["corroborated"], json!(true));
    assert_eq!(run.json["witnessed"], json!(false));
}

#[test]
fn a_witnessed_one_way_quote_is_accepted_and_recorded() {
    let case = case(Class::OneWay);
    case.witness("s-1", AFTER, &format!("yes. {} thanks", case.quote("a")));
    let run = case.typed("a");
    assert_eq!(run.code, Some(0), "{}", run.json);
    assert_eq!(run.json["witnessed"], json!(true));
    assert_eq!(run.json["state"], json!("answered"));
    assert_eq!(case.stored_answer().expect("answer").witnessed, Some(true));
}

#[test]
fn without_a_witnessed_turn_of_the_goal_session_a_one_way_answer_counts() {
    let case = case(Class::OneWay);
    case.witness("another-session", AFTER, "something else");
    let run = case.typed("a");
    assert_eq!(run.code, Some(0), "{}", run.json);
    assert_eq!(run.json["witnessed"], json!(false));
    assert_eq!(run.json["state"], json!("answered"));
    assert_eq!(case.stored_answer().expect("answer").witnessed, Some(false));
}

#[test]
fn without_a_witness_directory_a_one_way_answer_counts_and_stays_counted() {
    let case = case(Class::OneWay);
    let quote = case.quote("a");
    let out = must(
        case.command(&[
            "queue", "answer", &case.id, "--option", "a", "--quote", &quote,
        ])
        .output(),
        "hex starts",
    );
    assert_eq!(out.status.code(), Some(0));
    // Recording starts later: turns after the answer never unsettle or prove it.
    case.witness("s-1", &jiff::Timestamp::now().to_string(), &quote);
    let shown = case.run(&["queue", "show", &case.id]);
    assert_eq!(shown.json["record"]["answer"]["witnessed"], json!(false));
    assert_eq!(
        shown.json["record"]["state"],
        json!("answered"),
        "{}",
        shown.json
    );
}

#[test]
fn a_goal_session_without_a_session_id_has_no_turns_to_refuse_by() {
    let case = case(Class::OneWay);
    case.fix
        .session(&[("queue", json!(1)), ("session_id", Value::Null)]);
    let run = case.typed("a");
    assert_eq!(run.code, Some(0), "{}", run.json);
    assert_eq!(run.json["witnessed"], json!(false));
    assert_eq!(run.json["state"], json!("answered"));
    assert_eq!(case.stored_answer().expect("answer").witnessed, Some(false));
}

#[test]
fn a_two_way_typed_answer_ignores_the_witness() {
    let case = case(Class::TwoWay);
    case.witness("s-1", AFTER, "unrelated");
    assert_eq!(case.typed("a").code, Some(0));
    assert_eq!(case.stored_answer().expect("answer").witnessed, None);
}

#[test]
fn two_processes_answering_at_once_leave_one_answer() {
    let case = case(Class::TwoWay);
    let (mut a, mut b) = (case.spawn("a"), case.spawn("b"));
    let (a, b) = (a.wait().expect("a"), b.wait().expect("b"));
    let codes = [a.code(), b.code()];
    assert!(codes.contains(&Some(0)), "{codes:?}");
    assert!(codes.contains(&Some(1)), "{codes:?}");
    let stored = case.stored_answer().expect("one answer.json");
    let winner = if a.code() == Some(0) { "a" } else { "b" };
    assert_eq!(stored.option, winner);
    let dir = case.common().join("hex/queue").join(&case.id);
    assert_eq!(files_named(&dir, "answer.json"), 1);
}

#[test]
fn two_processes_giving_the_same_answer_both_succeed() {
    let case = case(Class::TwoWay);
    let (mut a, mut b) = (case.spawn("a"), case.spawn("a"));
    assert_eq!(a.wait().expect("a").code(), Some(0));
    assert_eq!(b.wait().expect("b").code(), Some(0));
    assert_eq!(case.stored_answer().expect("answer").option, "a");
}

fn files_named(dir: &Path, name: &str) -> usize {
    must(fs::read_dir(dir), "record dir")
        .flatten()
        .filter(|entry| entry.file_name() == name)
        .count()
}

#[test]
fn an_identical_link_proposal_is_a_noop_and_the_proposals_per_record_are_capped() {
    let case = case(Class::TwoWay);
    let first = answer(&case.common(), &case.id, &input(Credential::Link)).expect("proposal");
    assert!(first.proposal && !first.noop);
    let again = answer(&case.common(), &case.id, &input(Credential::Link)).expect("replay");
    assert!(again.proposal && again.noop);
    assert_eq!(
        case.view().proposals.len(),
        1,
        "an equal proposal adds none"
    );
    for count in 1..8 {
        let noted = AnswerInput {
            note: Some(format!("note {count}")),
            ..input(Credential::Link)
        };
        answer(&case.common(), &case.id, &noted).expect("proposal");
    }
    assert_eq!(case.view().proposals.len(), 8);
    let beyond = AnswerInput {
        note: Some("one more".to_owned()),
        ..input(Credential::Link)
    };
    refused(answer(&case.common(), &case.id, &beyond));
    assert_eq!(case.view().proposals.len(), 8);
    let repeat = answer(&case.common(), &case.id, &input(Credential::Link)).expect("replay");
    assert!(
        repeat.noop,
        "a proposal already held is still a noop at the cap"
    );
}

impl Case {
    /// Writes `bytes` as the Claude Code transcript of session `s-1`.
    fn raw_transcript(&self, bytes: &[u8]) {
        let dir = self.home.path().join(".claude/projects/-repo");
        must(fs::create_dir_all(&dir), "projects dir");
        must(fs::write(dir.join("s-1.jsonl"), bytes), "transcript");
    }

    fn said(&self) -> String {
        json!({"type": "user", "timestamp": AFTER,
            "message": {"role": "user", "content": self.quote("a")}})
        .to_string()
    }
}

#[test]
fn a_transcript_that_cannot_be_read_in_full_gives_no_verdict() {
    let broken = case(Class::TwoWay);
    let mut bytes = b"\xff\xfe not utf-8\n".to_vec();
    bytes.extend_from_slice(broken.said().as_bytes());
    broken.raw_transcript(&bytes);
    let run = broken.typed("a");
    assert_eq!(run.code, Some(0), "{}", run.json);
    assert_eq!(run.json["corroborated"], Value::Null, "{}", run.json);

    let huge = case(Class::TwoWay);
    let mut bytes = vec![b'x'; 33 * 1024 * 1024];
    bytes.push(b'\n');
    bytes.extend_from_slice(huge.said().as_bytes());
    huge.raw_transcript(&bytes);
    let run = huge.typed("a");
    assert_eq!(run.code, Some(0), "{}", run.json);
    assert_eq!(run.json["corroborated"], Value::Null, "{}", run.json);
}

#[test]
fn a_quote_with_json_escapes_is_found_in_the_transcript() {
    let case = case(Class::TwoWay);
    let quote = format!("go with \"a\" for {}\nnow", case.tail());
    case.transcript(&[json!({"type": "user", "timestamp": AFTER,
        "message": {"role": "user", "content": quote}})]);
    let run = case.run(&case.answer_args("a", &quote));
    assert_eq!(run.code, Some(0), "{}", run.json);
    assert_eq!(run.json["corroborated"], json!(true), "{}", run.json);
}
