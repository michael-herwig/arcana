//! The guard's whole-decision deadline: a `PreToolUse` decision that outlives
//! the deadline is answered with a deny naming the timeout before the client's
//! hook timeout cuts it off (a hook cut off with no decision lets the call
//! go ahead); a `Stop` that outlives it prints nothing, as a failed `Stop`
//! always has.
//!
//! The slow step is a test seam: the feature `test-seams` compiles a busy
//! computation into the decision and two variables that size it. A shipped
//! build has neither. Run these with `--features test-seams`.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// A hex project: only the memory file the guard looks for.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("tempdir: {error}"));
    let memory = dir.path().join(".agents/memory");
    std::fs::create_dir_all(&memory).unwrap_or_else(|error| panic!("mkdir: {error}"));
    std::fs::write(memory.join("hex.md"), "# hex\n")
        .unwrap_or_else(|error| panic!("write: {error}"));
    dir
}

struct Ran {
    stdout: String,
    code: Option<i32>,
    took: Duration,
}

/// Runs `hex guard` on `envelope` with the extra environment `env`.
fn guard(envelope: &Value, env: &[(&str, &str)]) -> Ran {
    let start = Instant::now();
    let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
    command
        .arg("guard")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (key, value) in env {
        command.env(key, value);
    }
    let mut child = command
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
    Ran {
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        code: output.status.code(),
        took: start.elapsed(),
    }
}

fn edit(project: &tempfile::TempDir) -> Value {
    let at = project.path().to_string_lossy().into_owned();
    json!({"event": "PreToolUse", "cwd": at, "client": "claude",
           "tool": {"name": "Edit", "input": {"file_path": format!("{at}/a.txt")}}})
}

/// A normal call answers nothing here and takes no part of the deadline.
#[test]
fn timing_a_normal_call_is_unchanged() {
    let dir = project();
    let ran = guard(&edit(&dir), &[]);
    assert_eq!(ran.stdout, "", "no opinion on a plain edit");
    assert_eq!(ran.code, Some(0));
    let best = (0..5)
        .map(|_| guard(&edit(&dir), &[]).took)
        .min()
        .unwrap_or_default();
    eprintln!("a normal guard call, best of five: {best:?}");
    assert!(best < Duration::from_secs(2), "{best:?}");
}

#[cfg(feature = "test-seams")]
mod seam {
    use super::*;

    fn stop(project: &tempfile::TempDir) -> Value {
        json!({"event": "Stop", "cwd": project.path().to_string_lossy()})
    }

    /// A 300 ms deadline and a 20 s busy step: the answer can only come from the watchdog.
    const HUNG: [(&str, &str); 2] = [
        ("HEX_TEST_GUARD_DEADLINE_MS", "300"),
        ("HEX_TEST_GUARD_SLOW_MS", "20000"),
    ];

    #[test]
    fn timing_a_hung_pre_tool_use_is_denied_before_the_hook_timeout() {
        let dir = project();
        let ran = guard(&edit(&dir), &HUNG);
        assert!(ran.took < Duration::from_secs(5), "{:?}", ran.took);
        assert_eq!(ran.code, Some(0));
        let answer: Value = serde_json::from_str(ran.stdout.trim())
            .unwrap_or_else(|error| panic!("one JSON line: {error}: {}", ran.stdout));
        assert_eq!(answer["decision"], "deny", "{answer}");
        let reason = answer["reason"].as_str().unwrap_or_default();
        assert!(
            reason.contains("timed out") && reason.contains("hex-guard"),
            "{reason}"
        );
        assert_eq!(ran.stdout.lines().count(), 1, "one answer, not two");
    }

    #[test]
    fn timing_a_hung_stop_prints_nothing_as_a_failed_stop_does() {
        let dir = project();
        let ran = guard(&stop(&dir), &HUNG);
        assert!(ran.took < Duration::from_secs(5), "{:?}", ran.took);
        assert_eq!(ran.code, Some(0));
        assert_eq!(ran.stdout, "");
    }

    /// A decision that ends before the deadline is not touched by it.
    #[test]
    fn timing_a_decision_inside_the_deadline_is_not_denied() {
        let dir = project();
        let ran = guard(
            &edit(&dir),
            &[
                ("HEX_TEST_GUARD_DEADLINE_MS", "5000"),
                ("HEX_TEST_GUARD_SLOW_MS", "100"),
            ],
        );
        assert_eq!(ran.stdout, "");
        assert_eq!(ran.code, Some(0));
    }
}

/// A shipped build reads neither variable: the same environment changes nothing.
#[cfg(not(feature = "test-seams"))]
#[test]
fn timing_a_shipped_build_ignores_the_seam_variables() {
    let dir = project();
    let ran = guard(
        &edit(&dir),
        &[
            ("HEX_TEST_GUARD_DEADLINE_MS", "1"),
            ("HEX_TEST_GUARD_SLOW_MS", "3000"),
        ],
    );
    assert_eq!(ran.stdout, "");
    assert!(ran.took < Duration::from_secs(2), "{:?}", ran.took);
}
