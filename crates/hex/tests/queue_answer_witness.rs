//! The reader of the turn witness that gates a typed `one_way` answer: it
//! opens each file without following a link, takes regular files only, refuses
//! an unparseable `created` and counts no turn a client wrapper marks as
//! machine-made. The witness files are raw files in the shape the console
//! writes; the writer's own contract is tested in `console_witness`.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use common::loopfix::{LoopFix, sample_question};
use hex::console::paths;
use hex::queue::answer::{AnswerError, AnswerInput, Answered, answer};
use hex::queue::store;
use hex::queue::types::{Answer, Class, Credential, Origin, State, Surface};
use hex::rundir::RunDir;
use hex::ulid;
use serde_json::{Value, json};

const SESSION: &str = "s-1";
const AFTER: &str = "2026-12-02T00:00:00Z";
const BEFORE: &str = "2026-11-30T00:00:00Z";

/// How long a read of a witness entry may take before it counts as a hang.
const HANG: Duration = Duration::from_secs(10);

fn must<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

/// A repository with goal session `s-1` and one `one_way` record.
struct Case {
    fix: LoopFix,
    id: String,
}

fn case() -> Case {
    let fix = LoopFix::new();
    fix.session(&[("queue", json!(1))]);
    let mut question = sample_question(&ulid::record_id());
    question.class = Class::OneWay;
    fix.write_question(&question);
    let case = Case {
        fix,
        id: question.id,
    };
    // The console is recording: a turn of the goal session that holds no quote.
    case.plain("heard.json", "not yet");
    case
}

impl Case {
    fn common(&self) -> PathBuf {
        self.fix.common_dir()
    }

    fn dir(&self) -> PathBuf {
        let dir = paths::witness_dir(&self.common());
        must(fs::create_dir_all(&dir), "witness dir");
        dir
    }

    /// The quote a human types to pick option `a`.
    fn quote(&self) -> String {
        let tail = self.id.get(self.id.len() - 6..).unwrap_or(&self.id);
        format!("go with a for {tail}")
    }

    /// The turn record as the console writes it.
    fn turn(session: &str, at: &str, text: &str) -> Value {
        json!({
            "schema_version": 1, "session_id": session, "kind": "prompt",
            "id": "p1", "at": at, "text": text,
        })
    }

    /// Writes a regular witness file named `name`.
    fn file(&self, name: &str, record: &Value) {
        must(
            fs::write(self.dir().join(name), format!("{record}\n")),
            "witness file",
        );
    }

    /// Writes a plain turn of the goal session after the record was raised.
    fn plain(&self, name: &str, text: &str) {
        self.file(name, &Self::turn(SESSION, AFTER, text));
    }

    fn input(&self) -> AnswerInput {
        AnswerInput {
            option: "a".to_owned(),
            note: None,
            credential: Credential::Typed,
            quote: Some(self.quote()),
            signature: None,
            origin: Origin {
                surface: Surface::Cli,
                server_id: None,
                epoch: None,
            },
        }
    }

    /// The typed answer, on a thread so a read that blocks fails the test.
    fn answer(&self) -> Result<Answered, AnswerError> {
        let (common, id, input) = (self.common(), self.id.clone(), self.input());
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(answer(&common, &id, &input));
        });
        // A check that opened a blocking entry never returns; that is a refusal the test reports as such.
        receiver.recv_timeout(HANG).unwrap_or_else(|_| {
            Err(AnswerError::Refused {
                why: "the witness check did not return: it opened a blocking entry".to_owned(),
                fix: String::new(),
            })
        })
    }

    fn stored(&self) -> Option<Answer> {
        must(store::read_all(&self.common()), "queue reads")
            .into_iter()
            .find(|stored| stored.question.id == self.id)
            .and_then(|stored| stored.answer)
    }

    /// The answer is refused `not_witnessed` and nothing is written.
    fn refused(&self, what: &str) {
        match self.answer() {
            Err(AnswerError::NotWitnessed(_)) => {}
            other => panic!("{what}: expected not_witnessed, got {other:?}"),
        }
        assert!(self.stored().is_none(), "{what}: an answer was written");
    }

    /// The answer applies, witnessed.
    fn accepted(&self, what: &str) {
        let done = must(self.answer(), what);
        assert_eq!(done.witnessed, Some(true), "{what}");
        assert_eq!(done.state, State::Answered, "{what}");
    }
}

// Links and files that are not regular

#[cfg(unix)]
#[test]
fn symlinked_or_non_regular_witness_file_skipped() {
    let case = case();
    let elsewhere = must(tempfile::tempdir(), "a temp dir");
    let target = elsewhere.path().join("turn.json");
    must(
        fs::write(
            &target,
            Case::turn(SESSION, AFTER, &case.quote()).to_string(),
        ),
        "the link target",
    );
    must(
        std::os::unix::fs::symlink(&target, case.dir().join("link.json")),
        "a symlink",
    );
    case.refused("a symlink to a matching file");

    must(fs::create_dir(case.dir().join("dir.json")), "a directory");
    case.refused("a directory");

    // `mknodat` is missing from rustix on macOS; the tool runs everywhere.
    let made = must(
        std::process::Command::new("mkfifo")
            .arg(case.dir().join("fifo.json"))
            .status(),
        "mkfifo",
    );
    assert!(made.success(), "mkfifo exits 0");
    case.refused("a fifo");

    case.plain("plain.json", &case.quote());
    case.accepted("the same quote in a regular file");
}

#[cfg(unix)]
#[test]
fn a_symlinked_witness_directory_is_not_read() {
    let case = case();
    let elsewhere = must(tempfile::tempdir(), "a temp dir");
    must(
        fs::write(
            elsewhere.path().join("turn.json"),
            Case::turn(SESSION, AFTER, &case.quote()).to_string(),
        ),
        "a turn outside",
    );
    let dir = paths::witness_dir(&case.common());
    must(fs::remove_dir_all(&dir), "the recorded turn goes");
    must(
        fs::create_dir_all(dir.parent().expect("console dir")),
        "console dir",
    );
    must(std::os::unix::fs::symlink(elsewhere.path(), &dir), "a link");
    // Nothing behind the link is read: the answer counts as unrecorded, not as witnessed.
    let done = must(case.answer(), "a symlinked witness directory");
    assert_eq!(done.witnessed, Some(false));
}

#[test]
fn a_corrupt_neighbour_does_not_hide_a_witnessed_turn() {
    let case = case();
    must(fs::write(case.dir().join("a.json"), "{ not json"), "junk");
    must(fs::write(case.dir().join("b.json"), ""), "empty");
    case.refused("only unreadable files");
    case.plain("c.json", &case.quote());
    case.accepted("a plain turn beside corrupt files");
}

#[test]
fn a_turn_of_a_newer_schema_or_over_the_size_limit_is_skipped() {
    let case = case();
    let mut newer = Case::turn(SESSION, AFTER, &case.quote());
    newer["schema_version"] = json!(2);
    case.file("newer.json", &newer);
    let padding = "x".repeat(300 * 1024);
    case.plain("huge.json", &format!("{} {padding}", case.quote()));
    case.refused("a newer schema and an oversized file");
}

#[test]
fn a_turn_before_the_record_or_of_another_session_is_skipped() {
    let case = case();
    case.file("early.json", &Case::turn(SESSION, BEFORE, &case.quote()));
    case.file("other.json", &Case::turn("s-2", AFTER, &case.quote()));
    case.file(
        "bad-at.json",
        &Case::turn(SESSION, "yesterday", &case.quote()),
    );
    case.refused("turns outside the window or the session");
}

// The created stamp

#[test]
fn unparseable_created_refused() {
    let case = case();
    case.plain("turn.json", &case.quote());
    must(
        answer(&case.common(), &case.id, &case.input()).map(|_| ()),
        "the intact record applies",
    );
    let other = self::case();
    other.plain("turn.json", &other.quote());
    // A record whose `created` is not a timestamp never decodes, so the queue
    // leaves it out and no witness can release it.
    let mut value: Value = must(
        serde_json::from_slice(&must(sample_question(&other.id).encode(), "a question")),
        "json",
    );
    value["class"] = json!("one_way");
    value["created"] = json!("yesterday");
    let run = must(RunDir::open(&other.common(), true), "run dir");
    must(
        run.replace(
            &["queue", &other.id],
            "question.json",
            value.to_string().as_bytes(),
        ),
        "a hand-written question",
    );
    assert!(answer(&other.common(), &other.id, &other.input()).is_err());
    assert!(other.stored().is_none());
}

// Machine turns

/// One turn per wrapper the client puts around machine-made turns.
const WRAPPERS: [&str; 6] = [
    "<task-notification>{quote}</task-notification>",
    "<system-reminder>{quote}</system-reminder>",
    "<local-command-caveat>{quote}</local-command-caveat>",
    "<command-name>/loop</command-name> {quote}",
    "<cross-session-message from=\"s-9\">{quote}</cross-session-message>",
    "done.\n[SYSTEM NOTIFICATION] background task finished\n{quote}",
];

#[test]
fn quote_only_in_a_machine_turn_refused() {
    for wrapper in WRAPPERS {
        let case = case();
        let text = wrapper.replace("{quote}", &case.quote());
        case.plain("machine.json", &text);
        case.refused(wrapper);
        case.plain("human.json", &case.quote());
        case.accepted(wrapper);
    }
}

#[test]
fn a_quote_that_is_itself_wrapped_is_refused_even_alone() {
    let case = case();
    let mut input = case.input();
    input.quote = Some(format!(
        "<system-reminder>{}</system-reminder>",
        case.quote()
    ));
    case.plain("turn.json", input.quote.as_deref().unwrap_or_default());
    let result = answer(&case.common(), &case.id, &input);
    assert!(
        matches!(result, Err(AnswerError::NotWitnessed(_))),
        "{result:?}"
    );
}
