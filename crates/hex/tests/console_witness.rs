//! Contract tests of the turn witness: the files the console writes from the
//! human's prompts and the question tool's typed answers, and the reader of
//! the queue's `answer` that trusts them.
//!
//! Every turn reaches the console through `POST /hook/v1/ingest` with the
//! hook secret in `X-Hex-Hook`, the only route that may carry witness text.
//! The server runs as the built `hex mcp` process, so the files are the ones
//! a real session leaves behind.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime};

use hex::console::paths;
use hex::queue::answer::{AnswerError, AnswerInput, answer};
use hex::queue::types::{Class, Credential, Origin, Surface};
use hex::ulid;
use serde_json::{Value, json};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;
#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use common::loopfix::{LoopFix, sample_question};
use console_common::{Server, TempRepo, block_on, hex_command, http_client};

const SESSION: &str = "s-1";
const DAY: Duration = Duration::from_hours(24);

// --- harness ------------------------------------------------------------------------

struct Live {
    repo: TempRepo,
    server: Server,
    secret: String,
}

fn must<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

fn live() -> Live {
    let repo = TempRepo::new();
    repo.copy_fixtures();
    repo.commit_all("fixtures");
    let server = must(Server::start(&repo, &[]), "the console starts");
    let secret = hook_secret(&repo);
    Live {
        repo,
        server,
        secret,
    }
}

/// The secret in the one registration file the server wrote.
fn hook_secret(repo: &TempRepo) -> String {
    let dir = repo.console_dir().join("servers");
    let entry = must(fs::read_dir(&dir), "the servers directory")
        .flatten()
        .find(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .unwrap_or_else(|| panic!("no registration file in {}", dir.display()));
    let text = must(fs::read_to_string(entry.path()), "the registration");
    let value: Value = must(serde_json::from_str(&text), "the registration is JSON");
    value
        .get("hook_secret")
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("the registration has no hook_secret"))
        .to_owned()
}

/// Posts one hook input to the ingest route with the hook secret.
fn post(live: &Live, input: &Value) {
    let url = format!("{}/hook/v1/ingest", live.server.base_url());
    let sent = block_on(async {
        http_client()
            .post(url)
            .header("X-Hex-Hook", &live.secret)
            .header("Content-Type", "application/json")
            .body(input.to_string())
            .send()
            .await
    });
    let status = must(sent, "the ingest answers").status();
    assert!(status.is_success(), "the ingest answered {status}");
}

/// A `SessionStart`, the call that binds the session to this server.
fn start(live: &Live) {
    post(
        live,
        &json!({"v": 1, "event": "SessionStart", "session_id": SESSION}),
    );
}

fn prompt(id: &str, text: &str) -> Value {
    json!({"v": 1, "event": "UserPromptSubmit", "session_id": SESSION,
           "prompt_id": id, "prompt": text})
}

/// The question tool's `PostToolUse` carrying the typed answer `text`.
fn typed_answer(tool_use_id: &str, text: &str) -> Value {
    json!({"v": 1, "event": "PostToolUse", "session_id": SESSION,
           "tool_name": "AskUserQuestion", "tool_use_id": tool_use_id, "answer": text})
}

fn witness_dir(repo: &TempRepo) -> PathBuf {
    paths::witness_dir(&repo.common_dir())
}

/// Every witness file with its parsed content, in name order.
fn witness_files(repo: &TempRepo) -> Vec<(PathBuf, Value)> {
    let Ok(entries) = fs::read_dir(witness_dir(repo)) else {
        return Vec::new();
    };
    let mut found: Vec<(PathBuf, Value)> = entries
        .flatten()
        .map(|entry| {
            let text = must(fs::read_to_string(entry.path()), "a witness file reads");
            let value = must(serde_json::from_str(&text), "a witness file is JSON");
            (entry.path(), value)
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

fn texts(repo: &TempRepo) -> Vec<String> {
    let mut found: Vec<String> = witness_files(repo)
        .iter()
        .filter_map(|(_, value)| value["text"].as_str().map(str::to_owned))
        .collect();
    found.sort();
    found
}

#[cfg(unix)]
fn entries_in(dir: &Path) -> usize {
    must(fs::read_dir(dir), "a directory reads").count()
}

/// Sets the modification time of `path` to `age` before now.
fn age(path: &Path, age: Duration) {
    let file = must(
        fs::OpenOptions::new().write(true).open(path),
        "the file opens",
    );
    must(
        file.set_modified(SystemTime::now() - age),
        "the mtime is set",
    );
}

// --- the file -------------------------------------------------------------------------

#[test]
fn a_prompt_leaves_one_file_of_the_documented_shape() {
    let live = live();
    let long = "é".repeat(5_000);
    post(&live, &prompt("p1", &format!("hello {long}")));
    let files = witness_files(&live.repo);
    assert_eq!(files.len(), 1, "{files:?}");
    let value = &files[0].1;
    let keys: Vec<&str> = value
        .as_object()
        .into_iter()
        .flat_map(|map| map.keys().map(String::as_str))
        .collect();
    let mut expected = vec!["at", "id", "kind", "schema_version", "session_id", "text"];
    let mut got = keys;
    got.sort_unstable();
    expected.sort_unstable();
    assert_eq!(got, expected);
    assert_eq!(value["schema_version"], json!(1));
    assert_eq!(value["session_id"], json!(SESSION));
    assert_eq!(value["kind"], json!("prompt"));
    assert_eq!(value["id"], json!("p1"));
    let at = value["at"].as_str().unwrap_or_default();
    assert!(at.parse::<jiff::Timestamp>().is_ok(), "at: {at}");
    let text = value["text"].as_str().unwrap_or_default();
    assert_eq!(text.chars().count(), 4_000, "the cap is in characters");
    assert!(text.starts_with("hello é"), "{text:.20}");
}

#[test]
fn a_typed_answer_leaves_an_answer_file() {
    let live = live();
    post(&live, &typed_answer("toolu_1", "typed by me"));
    let files = witness_files(&live.repo);
    assert_eq!(files.len(), 1, "{files:?}");
    assert_eq!(files[0].1["kind"], json!("answer"));
    assert_eq!(files[0].1["id"], json!("toolu_1"));
    assert_eq!(files[0].1["text"], json!("typed by me"));
}

#[cfg(unix)]
#[test]
fn witness_files_are_0600_in_a_0700_directory() {
    use std::os::unix::fs::PermissionsExt;

    let live = live();
    post(&live, &prompt("p1", "hello"));
    post(&live, &typed_answer("toolu_1", "typed"));
    let mode = |path: &Path| must(fs::metadata(path), "metadata").permissions().mode() & 0o777;
    assert_eq!(mode(&witness_dir(&live.repo)), 0o700);
    let files = witness_files(&live.repo);
    assert_eq!(files.len(), 2);
    for (path, _) in files {
        assert_eq!(mode(&path), 0o600, "{}", path.display());
    }
}

// --- one file per session, kind and id --------------------------------------------------

#[test]
fn repeat_of_a_turn_writes_nothing() {
    let live = live();
    post(&live, &prompt("p1", "first words"));
    let first = witness_files(&live.repo);
    assert_eq!(first.len(), 1);
    post(&live, &prompt("p1", "second words"));
    assert_eq!(
        witness_files(&live.repo),
        first,
        "a repeat leaves the first file, its `at` and its text as they were"
    );
    assert_eq!(first[0].1["text"], json!("first words"));

    // The same triple again, in the other arrival order for the answer kind.
    post(&live, &typed_answer("t-text-first", "typed once"));
    post(&live, &typed_answer("t-text-first", ""));
    post(&live, &typed_answer("t-text-first", "typed twice"));
    post(&live, &typed_answer("t-empty-first", ""));
    post(&live, &typed_answer("t-empty-first", "typed late"));
    post(&live, &typed_answer("t-empty-first", "typed later"));
    assert_eq!(
        texts(&live.repo),
        ["first words", "typed late", "typed once"],
        "an empty arrival leaves the id open; the first text kept stays"
    );
}

#[test]
fn a_prompt_and_an_answer_of_one_id_are_two_turns() {
    let live = live();
    post(&live, &prompt("same", "the prompt"));
    post(&live, &typed_answer("same", "the answer"));
    assert_eq!(texts(&live.repo), ["the answer", "the prompt"]);
}

#[test]
fn an_empty_id_is_never_deduplicated() {
    let live = live();
    post(&live, &prompt("", "one"));
    post(&live, &prompt("", "two"));
    post(&live, &typed_answer("", "three"));
    post(&live, &typed_answer("", "four"));
    assert_eq!(texts(&live.repo), ["four", "one", "three", "two"]);
}

// --- no symlink is followed ---------------------------------------------------------------

#[cfg(unix)]
#[test]
fn symlinked_witness_dir_refused() {
    use std::os::unix::fs::symlink;

    let live = live();
    start(&live);
    let outside = live.repo.temp_dir().join("outside");
    must(fs::create_dir(&outside), "the outside directory");
    let dir = witness_dir(&live.repo);
    must(symlink(&outside, &dir), "the link");
    post(&live, &prompt("p1", "hello"));
    post(&live, &typed_answer("toolu_1", "typed"));
    assert_eq!(entries_in(&outside), 0, "nothing is written through a link");
    assert!(
        must(fs::symlink_metadata(&dir), "the link stays").is_symlink(),
        "the link is not replaced"
    );
}

#[cfg(unix)]
#[test]
fn a_symlinked_witness_dir_is_not_swept() {
    use std::os::unix::fs::symlink;

    let live = live();
    let outside = live.repo.temp_dir().join("outside");
    must(fs::create_dir(&outside), "the outside directory");
    let stale = outside.join("stale.json");
    must(fs::write(&stale, "{}"), "the stale file");
    age(&stale, 8 * DAY);
    must(symlink(&outside, witness_dir(&live.repo)), "the link");
    start(&live);
    assert!(stale.exists(), "the sweep never reaches through a link");
}

#[cfg(unix)]
#[test]
fn a_symlink_or_directory_at_the_target_name_is_never_followed() {
    use std::os::unix::fs::symlink;

    let live = live();
    post(&live, &prompt("p1", "hello"));
    let files = witness_files(&live.repo);
    assert_eq!(files.len(), 1);
    let target = files[0].0.clone();
    let dir = witness_dir(&live.repo);

    // A link to a file that exists.
    let kept = live.repo.temp_dir().join("kept.txt");
    must(fs::write(&kept, "keep"), "the kept file");
    must(fs::remove_file(&target), "the file goes");
    must(symlink(&kept, &target), "the link");
    post(&live, &prompt("p1", "overwrite"));
    assert_eq!(must(fs::read_to_string(&kept), "kept reads"), "keep");
    assert!(must(fs::symlink_metadata(&target), "the link stays").is_symlink());
    assert_eq!(entries_in(&dir), 1, "no second file for the triple");

    // A link to a file that does not exist.
    let missing = live.repo.temp_dir().join("missing.txt");
    must(fs::remove_file(&target), "the link goes");
    must(symlink(&missing, &target), "the dangling link");
    post(&live, &prompt("p1", "create"));
    assert!(!missing.exists(), "a create never follows a dangling link");
    assert!(must(fs::symlink_metadata(&target), "the link stays").is_symlink());
    assert_eq!(entries_in(&dir), 1);

    // A directory.
    must(fs::remove_file(&target), "the link goes");
    must(fs::create_dir(&target), "the directory");
    post(&live, &prompt("p1", "again"));
    assert!(target.is_dir());
    assert_eq!(entries_in(&target), 0, "nothing is written into it");
    assert_eq!(entries_in(&dir), 1);
}

// --- the 7-day sweep ------------------------------------------------------------------------

#[test]
fn files_older_than_seven_days_are_swept_when_the_server_binds() {
    let live = live();
    let dir = witness_dir(&live.repo);
    must(fs::create_dir_all(&dir), "the witness directory");
    let [old, recent, fresh] = ["old.json", "recent.json", "fresh.json"].map(|name| {
        let path = dir.join(name);
        must(fs::write(&path, "{}"), "a witness file");
        path
    });
    age(&old, 8 * DAY);
    age(&recent, 6 * DAY);
    start(&live);
    assert!(!old.exists(), "a file over 7 days old goes");
    assert!(recent.exists(), "a file under 7 days old stays");
    assert!(fresh.exists());
}

// --- the reader of the queue's answer ------------------------------------------------------------

struct Goal {
    fix: LoopFix,
    id: String,
}

/// A repository whose goal session `s-1` holds one `one_way` record raised at `created`.
fn goal(created: &str) -> Goal {
    let fix = LoopFix::new();
    fix.session(&[("queue", json!(1))]);
    let mut question = sample_question(&ulid::record_id());
    question.class = Class::OneWay;
    created.clone_into(&mut question.created);
    "2090-01-08T00:00:00Z".clone_into(&mut question.expires_at);
    fix.write_question(&question);
    Goal {
        fix,
        id: question.id,
    }
}

impl Goal {
    fn quote(&self) -> String {
        let tail = self.id.get(self.id.len() - 6..).unwrap_or(&self.id);
        format!("go with a for {tail}")
    }

    /// Copies the witness files the console wrote into this repository.
    fn receive(&self, from: &TempRepo) {
        let dest = paths::witness_dir(&self.fix.common_dir());
        must(fs::create_dir_all(&dest), "the witness directory");
        for (path, _) in witness_files(from) {
            let name = path.file_name().unwrap_or_default();
            must(fs::copy(&path, dest.join(name)), "a witness file copies");
        }
    }

    fn answer_typed(&self) -> Result<hex::queue::answer::Answered, AnswerError> {
        let input = AnswerInput {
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
        };
        answer(&self.fix.common_dir(), &self.id, &input)
    }
}

#[test]
fn a_witnessed_quote_is_accepted() {
    let live = live();
    let goal = goal("2026-12-01T00:00:00Z");
    post(
        &live,
        &prompt("p1", &format!("yes. {} thanks", goal.quote())),
    );
    goal.receive(&live.repo);
    match goal.answer_typed() {
        Ok(done) => assert_eq!(done.witnessed, Some(true)),
        Err(error) => panic!("the witnessed quote was refused: {error}"),
    }
}

#[test]
fn an_absent_quote_is_refused_not_witnessed() {
    let live = live();
    let goal = goal("2026-12-01T00:00:00Z");
    post(&live, &prompt("p1", "something the human said"));
    goal.receive(&live.repo);
    assert!(matches!(
        goal.answer_typed(),
        Err(AnswerError::NotWitnessed(_))
    ));
}

#[test]
fn without_a_recorded_turn_a_one_way_answer_counts_and_says_so() {
    let live = live();
    start(&live);
    let goal = goal("2026-12-01T00:00:00Z");
    goal.receive(&live.repo);
    let quote = goal.quote();
    let run = goal.fix.run(&[
        "queue", "answer", &goal.id, "--option", "a", "--quote", &quote,
    ]);
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert!(
        run.stdout
            .contains("note: accepted without a witnessed turn"),
        "{}",
        run.stdout
    );
}

/// Grim's launcher changes directory before it runs the hook, so the payload's `cwd` names the
/// project. The option the human picked is their answer.
#[test]
fn a_hook_run_from_a_foreign_directory_witnesses_a_picked_option() {
    let live = live();
    let elsewhere = must(tempfile::tempdir(), "a temp dir");
    let payload = json!({
        "session_id": SESSION, "cwd": live.repo.root(),
        "tool_name": "AskUserQuestion", "tool_use_id": "toolu_1",
        "tool_input": {"questions": [{"question": "Proceed?", "options": [{"label": "Go left"}]}]},
        "tool_response": {"answers": {"Proceed?": "Go left"}},
    });
    let mut hook = must(
        hex_command()
            .args(["hook", "PostToolUse"])
            .current_dir(elsewhere.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn(),
        "hex hook starts",
    );
    let mut input = hook.stdin.take().unwrap_or_else(|| panic!("hook stdin"));
    must(
        input.write_all(payload.to_string().as_bytes()),
        "the payload",
    );
    drop(input);
    assert!(must(hook.wait(), "hex hook ends").success());
    assert_eq!(texts(&live.repo), ["Go left"]);
}

#[test]
fn a_quote_witnessed_before_the_record_was_raised_is_not_a_witness() {
    let live = live();
    let goal = goal("2090-01-01T00:00:00Z");
    post(&live, &prompt("p1", &goal.quote()));
    goal.receive(&live.repo);
    match goal.answer_typed() {
        Ok(done) => assert_eq!(done.witnessed, Some(false)),
        Err(error) => panic!("no turn after the record, so the answer counts: {error}"),
    }
}
