//! Guard rule H, the decision queue, past the literal path: a Bash word whose
//! glob can match the queue directory names it, in the command and in the
//! `-c` text of a shell; a variable or a computed path stays a miss. The last
//! test measures what one edit costs when the queue holds many records.

use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

use common::loopfix::{LoopFix, sample_event, sample_question};
use common::witnessed::write_witnessed_answer;
use hex::console::paths;
use hex::queue::types::{Class, EventKind};
use hex::ulid;
use serde_json::{Value, json};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

// --- helpers -----------------------------------------------------------------------

/// What `hex guard` answered to `envelope`: `None` for no opinion, else the
/// decision and its reason.
fn guard(fix: &LoopFix, envelope: &Value) -> Option<(String, String)> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("guard")
        .current_dir(fix.root())
        .env("HOME", fix.root())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|error| panic!("the hex binary starts: {error}"));
    child
        .stdin
        .take()
        .unwrap_or_else(|| panic!("stdin is piped"))
        .write_all(envelope.to_string().as_bytes())
        .unwrap_or_else(|error| panic!("the envelope is written: {error}"));
    let output = child
        .wait_with_output()
        .unwrap_or_else(|error| panic!("the guard ends: {error}"));
    let text = String::from_utf8_lossy(&output.stdout);
    if text.trim().is_empty() {
        return None;
    }
    let answer: Value = serde_json::from_str(text.trim())
        .unwrap_or_else(|error| panic!("the guard prints one JSON line: {error}: {text}"));
    let field = |key: &str| {
        answer
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    Some((field("decision"), field("reason")))
}

fn root(fix: &LoopFix) -> String {
    dunce::canonicalize(fix.root())
        .unwrap_or_else(|error| panic!("the root resolves: {error}"))
        .to_string_lossy()
        .into_owned()
}

fn bash(fix: &LoopFix, command: &str) -> Value {
    json!({"event": "PreToolUse", "cwd": root(fix), "client": "codex",
           "tool": {"name": "Bash", "input": {"command": command}}})
}

#[track_caller]
fn denied(answer: Option<(String, String)>, what: &str) -> String {
    let (decision, reason) =
        answer.unwrap_or_else(|| panic!("{what}: the guard answered nothing, a deny was expected"));
    assert_eq!(decision, "deny", "{what}: {reason}");
    reason
}

/// A one-way record, which folds to `parked`.
fn parked(fix: &LoopFix, id: &str) {
    let mut record = sample_question(id);
    record.class = Class::OneWay;
    fix.write_question(&record);
}

// --- globs ---------------------------------------------------------------------------

#[test]
fn a_glob_that_can_match_the_queue_directory_is_denied() {
    let fix = LoopFix::new();
    parked(&fix, "d01ARZ3NDEKTSV4RRFFQ6AAAAAA");
    let common = fix.common_dir().to_string_lossy().into_owned();
    for command in [
        "cat .git/hex/q*/d1/question.json".to_owned(),
        "cat .git/hex/queu?/d1".to_owned(),
        "cat .git/hex/[q]ueue/d1/question.json".to_owned(),
        "cat .git/hex/[a-z]ueue/d1".to_owned(),
        "cat .git/hex/[!a-p]ueue/d1".to_owned(),
        "cat .git/h*/queue/d1".to_owned(),
        "cat .git/*/q*".to_owned(),
        "cat .git/hex/*/d1/question.json".to_owned(),
        "ls .git/hex/*".to_owned(),
        "rm -rf .git/hex/q*".to_owned(),
        "cat .g*/hex/queue/d1".to_owned(),
        "cat .git/**/question.json".to_owned(),
        "echo '{}' > .git/hex/q*/d1/answer.json".to_owned(),
        "cat --file=.git/hex/q*/d1/question.json".to_owned(),
        "cd .git/hex && cat q*/d1/question.json".to_owned(),
        "cd .git && cat hex/q*".to_owned(),
        "cd src && cat ../.git/hex/q*/d1".to_owned(),
        "echo ok; cat .git/hex/q*/d1".to_owned(),
        format!("cat {common}/hex/q*/d1/question.json"),
        format!("cat {common}/hex/*"),
        // Inside the `-c` text of a shell, `eval` included, with and without a `cd`.
        "sh -c 'cat .git/hex/q*/d1/question.json'".to_owned(),
        "bash -c \"cd .git/hex && cat q*/d1\"".to_owned(),
        "bash -c 'cd .git/hex && cat queue/d1/question.json'".to_owned(),
        "zsh -c 'cat .git/hex/queu?/d1'".to_owned(),
        "eval 'cat .git/hex/q*/d1'".to_owned(),
        "eval cat .git/hex/q*/d1".to_owned(),
        "sudo bash -lc 'cat .git/hex/q*'".to_owned(),
        "bash -c \"sh -c 'cat .git/hex/q*/d1'\"".to_owned(),
    ] {
        let reason = denied(guard(&fix, &bash(&fix, &command)), &command);
        assert!(reason.contains("decision queue"), "{command}: {reason}");
    }
}

#[test]
fn a_glob_that_cannot_match_the_queue_directory_gets_no_opinion() {
    let fix = LoopFix::new();
    parked(&fix, "d01ARZ3NDEKTSV4RRFFQ6AAAAAA");
    for command in [
        "ls *.rs",
        "ls .git/*",
        "cat .git/hex/c*/x",
        "cat .git/hex/con*/x",
        "cat .git/hex/[a-p]ueue/x",
        "cat .git/hex/q*s/x",
        "cat .git/hex/qu*ues/x",
        "cat src/q*",
        "cat hex/q*",
        "cat README*",
        "grep -r foo .*",
        "grep -r foo **/*.rs",
        "find . -name '*queue*'",
        "git ls-files 'crates/**/queue/*.rs'",
        "cat crates/hex/src/q*/mod.rs",
        "sh -c 'cat src/q*'",
        "sh -c 'ls *.rs'",
        "bash -c \"cd crates && cat */queue/mod.rs\"",
        "[ -d .git ] && echo yes",
        "echo $(( 2 * 3 ))",
    ] {
        assert_eq!(guard(&fix, &bash(&fix, command)), None, "{command}");
    }
}

/// What the guard cannot see: a path built at run time. The queue's own
/// verbs and the console's checks stay the boundary.
#[test]
fn a_variable_or_a_computed_path_stays_a_miss() {
    let fix = LoopFix::new();
    parked(&fix, "d01ARZ3NDEKTSV4RRFFQ6AAAAAA");
    for command in [
        "d=.git/hex; cat $d/queue/d1/question.json",
        "q=que; cat .git/hex/${q}ue/d1/question.json",
        "cat .git/hex/$(echo queue)/d1/question.json",
        "cat \"$(git rev-parse --git-common-dir)\"/hex/q*/d1",
        "cat .git/hex/{queue,x}/d1/question.json",
        "sh -c 'd=.git/hex; cat $d/queue/d1'",
        "sh -c 'cat .git/hex/$(echo queue)/d1'",
        "eval \"$(echo Y2F0IC5naXQvaGV4L3F1ZXVlL2QxCg== | base64 -d)\"",
        "sh read-queue.sh",
    ] {
        assert_eq!(guard(&fix, &bash(&fix, command)), None, "{command}");
    }
}

// --- the cost of one edit ------------------------------------------------------------

/// Writes `bytes` to a new file `name` in `dir`: mode 0600, one link, no
/// fsync, which is all the guard's reader checks (the publish path costs an
/// fsync per file, minutes at thousands of records).
fn plain_write(dir: &Path, name: &str, bytes: &[u8]) {
    let path = dir.join(name);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options
        .open(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    file.write_all(bytes)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
}

/// Adds `count` withdrawn (terminal) records under `hex/queue/`.
fn add_terminal(fix: &LoopFix, count: usize) {
    let queue = fix.common_dir().join("hex/queue");
    for _ in 0..count {
        let id = format!("d{}", ulid::next());
        let question = sample_question(&id)
            .encode()
            .unwrap_or_else(|error| panic!("the question is valid: {error}"));
        let event = sample_event(&id, EventKind::Withdrawn, json!({}))
            .encode()
            .unwrap_or_else(|error| panic!("the event is valid: {error}"));
        let events = queue.join(&id).join("events");
        let mut dirs = std::fs::DirBuilder::new();
        dirs.recursive(true);
        #[cfg(unix)]
        dirs.mode(0o700);
        dirs.create(&events)
            .unwrap_or_else(|error| panic!("{}: {error}", events.display()));
        plain_write(&queue.join(&id), "question.json", &question);
        plain_write(&events, &format!("{}.json", ulid::next()), &event);
    }
}

#[test]
fn a_running_loop_refuses_edits_past_the_queue_size_cap() {
    let fix = LoopFix::new();
    fix.session(&[("queue", json!(1))]);
    let queue = fix.common_dir().join("hex/queue");
    for n in 0..1025 {
        std::fs::create_dir_all(queue.join(format!("d{n:05}")))
            .unwrap_or_else(|error| panic!("{error}"));
    }
    let envelope = json!({"event": "PreToolUse", "cwd": root(&fix), "client": "codex",
        "tool": {"name": "Edit", "input": {"file_path": format!("{}/README.md", root(&fix))}}});
    let reason = denied(guard(&fix, &envelope), "edit past the cap");
    assert!(reason.contains("over 1024 records"), "{reason}");
}

/// The least of `runs` wall-clock times, in milliseconds, of the guard deciding one edit.
fn best_edit(fix: &LoopFix, runs: usize) -> f64 {
    let envelope = json!({"event": "PreToolUse", "cwd": root(fix), "client": "codex",
        "tool": {"name": "Edit", "input": {"file_path": format!("{}/README.md", root(fix))}}});
    (0..runs)
        .map(|_| {
            let start = Instant::now();
            let answer = guard(fix, &envelope);
            let spent = start.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(answer, None, "the edit is not blocked");
            spent
        })
        .fold(f64::MAX, f64::min)
}

/// Measures the guard's per-edit cost with a running queue loop and 0, 1,000
/// and 5,000 terminal records, then with a few unreleased typed `one_way`
/// answers and a witness directory of 300 files. Run by hand on a release
/// build: `cargo nextest run --release -p hex --test guard_rule_h
/// --run-ignored only guard_edit_cost_report --no-capture`.
#[test]
#[ignore = "measurement: run by hand on a release build, see the doc comment"]
fn guard_edit_cost_report() {
    let fix = LoopFix::new();
    fix.session(&[("queue", json!(1))]);
    let mut report = Vec::new();
    let mut have = 0;
    for target in [0, 1_000, 5_000] {
        add_terminal(&fix, target - have);
        have = target;
        report.push(format!(
            "{have} terminal records: {:.1} ms",
            best_edit(&fix, 5)
        ));
    }
    // A few unreleased typed answers: each is proved again on every read.
    for _ in 0..5 {
        let id = format!("d{}", ulid::next());
        let mut record = sample_question(&id);
        record.class = Class::OneWay;
        fix.write_question(&record);
        write_witnessed_answer(&fix, &id, "a");
    }
    let witness = paths::witness_dir(&fix.common_dir());
    for n in 0..300 {
        let turn = json!({"schema_version": 1, "session_id": "s-1", "kind": "prompt",
            "id": format!("p{n}"), "at": "2026-12-06T00:00:00Z", "text": format!("filler {n}")});
        plain_write(
            &witness,
            &format!("{}.json", ulid::next()),
            turn.to_string().as_bytes(),
        );
    }
    report.push(format!(
        "{have} terminal, 5 unreleased typed answers, 300 witness files: {:.1} ms",
        best_edit(&fix, 5)
    ));
    eprintln!("guard per-edit cost, best of five:\n{}", report.join("\n"));
}
