//! Guard rule H, the decision queue: the agent stays out of `hex/queue/`, a
//! subagent does not run `queue answer`, and a running loop does not edit the
//! paths a parked or frozen decision blocks. Each test runs the built
//! `hex guard` on a hook envelope against a fixture repository.

use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::process::{Command, Stdio};

use common::loopfix::{LoopFix, sample_event, sample_question};
use hex::queue::types::{Class, EventKind};
use hex::rundir::RunDir;
use hex::ulid;
use serde_json::{Value, json};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

const ID_A: &str = "d01ARZ3NDEKTSV4RRFFQ6AAAAAA";
const ID_B: &str = "d01ARZ3NDEKTSV4RRFFQ6BBBBBB";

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

fn edit(fix: &LoopFix, tool: &str, path: &str) -> Value {
    let key = if tool == "NotebookEdit" {
        "notebook_path"
    } else {
        "file_path"
    };
    json!({"event": "PreToolUse", "cwd": root(fix), "client": "codex",
           "tool": {"name": tool, "input": {key: path}}})
}

fn denied(answer: Option<(String, String)>) -> String {
    let (decision, reason) = answer.unwrap_or_else(|| panic!("the guard answered nothing"));
    assert_eq!(decision, "deny", "{reason}");
    reason
}

/// A running loop that keeps a queue.
fn running(fix: &LoopFix) {
    fix.session(&[("queue", json!(1))]);
}

/// A one-way record, which folds to `parked`, blocking `paths`.
fn parked_blocking(fix: &LoopFix, id: &str, paths: &[&str]) {
    let mut record = sample_question(id);
    record.class = Class::OneWay;
    record.blocks.paths = paths.iter().map(|p| (*p).to_owned()).collect();
    fix.write_question(&record);
}

/// Writes `bytes` to a new file `name` in `dir`: mode 0600, one link, no
/// fsync, which is all the guard's reader checks (the publish path costs an
/// fsync per file, minutes at 257 records).
fn plain_write(dir: &std::path::Path, name: &str, bytes: &[u8]) {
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

/// Creates `count` records under `hex/queue/`; `withdrawn` ones carry a
/// terminal event, the others stay non-terminal. The first record goes
/// through the real publish path, the rest are written directly.
fn fill(fix: &LoopFix, count: usize, withdrawn: bool) {
    let queue = fix.common_dir().join("hex/queue");
    for n in 0..count {
        let id = format!("d{}", ulid::next());
        if n == 0 {
            fix.write_question(&sample_question(&id));
            if withdrawn {
                fix.append_event(&sample_event(&id, EventKind::Withdrawn, json!({})));
            }
            continue;
        }
        let question = sample_question(&id)
            .encode()
            .unwrap_or_else(|error| panic!("the question is valid: {error}"));
        let mut dirs = std::fs::DirBuilder::new();
        dirs.recursive(true);
        #[cfg(unix)]
        dirs.mode(0o700);
        let events = queue.join(&id).join("events");
        let record = if withdrawn { &events } else { &queue.join(&id) };
        dirs.create(record)
            .unwrap_or_else(|error| panic!("{}: {error}", record.display()));
        plain_write(&queue.join(&id), "question.json", &question);
        if withdrawn {
            let event = sample_event(&id, EventKind::Withdrawn, json!({}))
                .encode()
                .unwrap_or_else(|error| panic!("the event is valid: {error}"));
            plain_write(&events, &format!("{}.json", ulid::next()), &event);
        }
    }
}

// --- the queue directory -----------------------------------------------------------

#[test]
fn every_edit_tool_is_denied_on_a_queue_file() {
    let fix = LoopFix::new();
    parked_blocking(&fix, ID_A, &[]);
    let file = fix
        .common_dir()
        .join("hex/queue")
        .join(ID_A)
        .join("question.json");
    for tool in ["Edit", "Write", "MultiEdit", "NotebookEdit"] {
        let reason = denied(guard(&fix, &edit(&fix, tool, &file.to_string_lossy())));
        assert!(reason.contains("decision queue"), "{tool}: {reason}");
    }
}

#[test]
fn an_edit_beside_the_queue_gets_no_opinion() {
    let fix = LoopFix::new();
    let common = fix.common_dir();
    for path in [
        common.join("hex/queues/x.json"),
        common.join("hex/goal-session.json.bak"),
        fix.root().join("crates/hex/src/queue/mod.rs"),
    ] {
        let envelope = edit(&fix, "Edit", &path.to_string_lossy());
        assert_eq!(guard(&fix, &envelope), None, "{}", path.display());
    }
}

#[test]
fn a_bash_command_naming_the_queue_directory_is_denied() {
    let fix = LoopFix::new();
    parked_blocking(&fix, ID_A, &[]);
    for command in [
        "echo '{}' > .git/hex/queue/d1/answer.json",
        "cat .git/hex/queue/d1/question.json",
        "cat \"$(git rev-parse --git-common-dir)/hex/queue/d1/question.json\"",
        "rm -rf ../.git/hex/queue",
        "cat .git/hex/\"queue\"/d1",
        "cat .git//hex/./queue/d1",
        "cd .git/hex && cat queue/d1/question.json",
        "tee -a < /dev/null .GIT/HEX/QUEUE/d1",
    ] {
        let reason = denied(guard(&fix, &bash(&fix, command)));
        assert!(reason.contains("decision queue"), "{command}: {reason}");
    }
}

#[test]
fn a_bash_command_resolving_into_the_queue_is_denied() {
    let fix = LoopFix::new();
    parked_blocking(&fix, ID_A, &[]);
    // A shell eats `\`, so the command names the directory with `/` as Git Bash would.
    let dir = fix.common_dir().join("hex/queue");
    let fwd = |path: &std::path::Path| path.to_string_lossy().replace('\\', "/");
    let spaced = format!("cat {}/{ID_A}/question.json", fwd(&dir));
    denied(guard(&fix, &bash(&fix, &spaced)));
    let from_hex = format!(
        "cd {} && cat queue/{ID_A}/question.json",
        fwd(dir.parent().expect("parent"))
    );
    denied(guard(&fix, &bash(&fix, &from_hex)));
}

#[test]
fn bash_commands_that_only_look_like_the_queue_get_no_opinion() {
    let fix = LoopFix::new();
    for command in [
        "ls",
        "cat crates/hex/src/queue/mod.rs",
        "hex queue show d1 --json",
        "ls .git/hex",
        "cat .git/hex/queues/x",
        "cat .git/hex/queue-ui/x",
        "cd crates/hex && cat src/queue/store.rs",
    ] {
        assert_eq!(guard(&fix, &bash(&fix, command)), None, "{command}");
    }
}

// --- subagent answers --------------------------------------------------------------

#[test]
fn a_subagent_may_not_run_queue_answer() {
    let fix = LoopFix::new();
    for command in [
        "hex queue answer d1 --option a --quote 'take a'",
        "hex --json queue answer d1 --option a",
        "bash -c 'hex queue answer d1 --option a'",
        "cd /tmp && rtk hex queue answer d1",
    ] {
        let mut envelope = bash(&fix, command);
        envelope["agent_id"] = json!("agent-7");
        let reason = denied(guard(&fix, &envelope));
        assert!(reason.contains("subagent"), "{command}: {reason}");
    }
    let mut nested = bash(&fix, "hex queue answer d1 --option a");
    nested["raw"] = json!({"agent_id": "agent-7"});
    denied(guard(&fix, &nested));
}

#[test]
fn the_main_thread_and_other_subagent_calls_may_answer_or_look() {
    let fix = LoopFix::new();
    let answer = "hex queue answer d1 --option a --quote 'take a'";
    assert_eq!(guard(&fix, &bash(&fix, answer)), None, "no agent_id");
    let mut blank = bash(&fix, answer);
    blank["agent_id"] = json!("");
    assert_eq!(guard(&fix, &blank), None, "empty agent_id");
    for command in [
        "hex queue show d1 --json",
        "hex queue list",
        "git log --grep 'queue answer'",
    ] {
        let mut envelope = bash(&fix, command);
        envelope["agent_id"] = json!("agent-7");
        assert_eq!(guard(&fix, &envelope), None, "{command}");
    }
}

// --- parked and frozen paths during a running loop ---------------------------------

#[test]
fn a_running_loop_may_not_edit_the_paths_a_parked_decision_blocks() {
    let fix = LoopFix::new();
    parked_blocking(&fix, ID_A, &["src/**", "docs/guide.md"]);
    running(&fix);
    let at = root(&fix);
    for tool in ["Edit", "Write", "MultiEdit", "NotebookEdit"] {
        let reason = denied(guard(
            &fix,
            &edit(&fix, tool, &format!("{at}/src/deep/a.rs")),
        ));
        assert!(
            reason.contains(ID_A) && reason.contains("parked"),
            "{reason}"
        );
    }
    denied(guard(
        &fix,
        &edit(&fix, "Edit", &format!("{at}/docs/guide.md")),
    ));
    for path in ["README.md", "docs/other.md", "srcs/a.rs"] {
        let envelope = edit(&fix, "Edit", &format!("{at}/{path}"));
        assert_eq!(guard(&fix, &envelope), None, "{path}");
    }
}

#[test]
fn a_frozen_decision_blocks_its_paths_too() {
    let fix = LoopFix::new();
    let mut record = sample_question(ID_A);
    record.blocks.paths = vec!["src/**".to_owned()];
    fix.write_question(&record);
    fix.append_event(&sample_event(
        ID_A,
        EventKind::Proceeded,
        json!({"option": "a", "base_sha": "0123456789abcdef0123456789abcdef01234567"}),
    ));
    let target = format!("{}/src/a.rs", root(&fix));
    running(&fix);
    assert_eq!(guard(&fix, &edit(&fix, "Edit", &target)), None, "assumed");
    fix.append_event(&sample_event(
        ID_A,
        EventKind::Frozen,
        json!({"steps": [], "commits": []}),
    ));
    let reason = denied(guard(&fix, &edit(&fix, "Edit", &target)));
    assert!(reason.contains("frozen"), "{reason}");
}

#[test]
fn a_withdrawn_decision_blocks_nothing() {
    let fix = LoopFix::new();
    parked_blocking(&fix, ID_A, &["src/**"]);
    fix.append_event(&sample_event(ID_A, EventKind::Withdrawn, json!({})));
    running(&fix);
    let envelope = edit(&fix, "Edit", &format!("{}/src/a.rs", root(&fix)));
    assert_eq!(guard(&fix, &envelope), None);
}

#[test]
fn without_a_running_queue_loop_the_paths_stay_editable() {
    let fix = LoopFix::new();
    parked_blocking(&fix, ID_A, &["src/**"]);
    let envelope = edit(&fix, "Edit", &format!("{}/src/a.rs", root(&fix)));
    assert_eq!(guard(&fix, &envelope), None, "no goal session");
    fix.session(&[]);
    assert_eq!(guard(&fix, &envelope), None, "no queue key");
    fix.session(&[("queue", json!(1)), ("state", json!("paused"))]);
    assert_eq!(guard(&fix, &envelope), None, "paused");
}

// --- bounds and failures -----------------------------------------------------------

#[test]
fn a_queue_of_more_than_256_non_terminal_records_is_a_failure() {
    let fix = LoopFix::new();
    fill(&fix, 257, false);
    running(&fix);
    let envelope = edit(&fix, "Edit", &format!("{}/src/a.rs", root(&fix)));
    let reason = denied(guard(&fix, &envelope));
    assert!(reason.starts_with("hex-guard failed:"), "{reason}");
    assert!(reason.contains("256"), "{reason}");
    assert!(reason.contains("Fix:"), "{reason}");
}

#[test]
fn more_than_256_terminal_records_do_not_stop_an_edit() {
    let fix = LoopFix::new();
    fill(&fix, 257, true);
    running(&fix);
    let envelope = edit(&fix, "Edit", &format!("{}/src/a.rs", root(&fix)));
    assert_eq!(guard(&fix, &envelope), None);
}

#[test]
fn a_queue_of_exactly_256_records_is_read() {
    let fix = LoopFix::new();
    fill(&fix, 256, false);
    running(&fix);
    let envelope = edit(&fix, "Edit", &format!("{}/src/a.rs", root(&fix)));
    assert_eq!(guard(&fix, &envelope), None);
}

#[test]
fn a_corrupt_record_denies_while_a_loop_runs_and_is_ignored_otherwise() {
    let fix = LoopFix::new();
    parked_blocking(&fix, ID_A, &[]);
    RunDir::open(&fix.common_dir(), true)
        .unwrap_or_else(|error| panic!("the run directory opens: {error}"))
        .publish(&["queue", ID_B], "question.json", b"{not json")
        .unwrap_or_else(|error| panic!("the corrupt record is written: {error}"));
    let envelope = edit(&fix, "Edit", &format!("{}/src/a.rs", root(&fix)));
    assert_eq!(guard(&fix, &envelope), None, "no running loop");
    running(&fix);
    let reason = denied(guard(&fix, &envelope));
    assert!(reason.starts_with("hex-guard failed:"), "{reason}");
    assert!(reason.contains("unreadable"), "{reason}");
}

#[test]
fn a_corrupt_session_denies_an_edit_like_any_other_unreadable_state() {
    let fix = LoopFix::new();
    running(&fix);
    std::fs::write(
        fix.common_dir().join("hex/goal-session.json"),
        b"{\"queue\": \"yes\"}",
    )
    .unwrap_or_else(|error| panic!("the session is overwritten: {error}"));
    let envelope = edit(&fix, "Edit", &format!("{}/src/a.rs", root(&fix)));
    let reason = denied(guard(&fix, &envelope));
    assert!(reason.starts_with("hex-guard failed:"), "{reason}");
}
