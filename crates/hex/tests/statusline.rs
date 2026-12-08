//! `hex statusline` and `spend::reading`: the stdin cap, control characters,
//! the file it writes, `--record`, a missing session id and a stale reading.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use common::loopfix::LoopFix;
use hex::rundir::{RunDir, RunDirError};
use hex::spend::{self, SCHEMA_VERSION};
use serde_json::{Value, json};

const RESET_EPOCH: i64 = 1_790_000_000;

/// Runs `hex statusline <args>` in `cwd` with `stdin` and a minimal environment.
fn run_in(cwd: &Path, args: &[&str], stdin: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("statusline")
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", cwd)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("the hex binary starts: {error}"));
    let mut pipe = child.stdin.take().unwrap_or_else(|| panic!("a stdin pipe"));
    // The child may exit before it has read an oversized payload.
    let _ = pipe.write_all(stdin);
    drop(pipe);
    child
        .wait_with_output()
        .unwrap_or_else(|error| panic!("the hex binary ends: {error}"))
}

fn run(fix: &LoopFix, args: &[&str], stdin: &[u8]) -> Output {
    run_in(fix.root(), args, stdin)
}

fn payload(session: &str, cost: f64, five: f64) -> Vec<u8> {
    json!({
        "session_id": session,
        "cost": {"total_cost_usd": cost},
        "rate_limits": {
            "five_hour": {"used_percentage": five, "resets_at": RESET_EPOCH},
            "seven_day": {"used_percentage": 7},
        },
    })
    .to_string()
    .into_bytes()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The text is exactly one non-empty line and holds no control character.
fn assert_one_clean_line(text: &str) {
    assert!(text.ends_with('\n'), "{text:?}");
    let body = text.trim_end_matches('\n');
    assert!(!body.is_empty() && !body.contains('\n'), "{text:?}");
    assert!(!body.chars().any(char::is_control), "{text:?}");
}

fn spend_path(fix: &LoopFix, session: &str) -> std::path::PathBuf {
    fix.common_dir()
        .join("hex/spend")
        .join(format!("{session}.json"))
}

fn stored(fix: &LoopFix, session: &str) -> Value {
    let run = RunDir::open(&fix.common_dir(), false)
        .unwrap_or_else(|error| panic!("the hex directory opens: {error}"));
    let bytes = run
        .read(&["spend"], &format!("{session}.json"), 4096)
        .unwrap_or_else(|error| panic!("the spend file reads under the run-file checks: {error}"));
    serde_json::from_slice(&bytes).unwrap_or_else(|error| panic!("the spend file is JSON: {error}"))
}

#[test]
fn it_prints_one_line_and_writes_the_spend_file() {
    let fix = LoopFix::new();
    let out = run(&fix, &[], &payload("sess-1", 0.42, 12.0));
    assert_eq!(out.status.code(), Some(0));
    let line = stdout(&out);
    assert_one_clean_line(&line);
    for part in ["$0.42", "5h 12%", "7d 7%"] {
        assert!(line.contains(part), "{part} in {line:?}");
    }
    let file = stored(&fix, "sess-1");
    let keys: Vec<&str> = file
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "schema_version",
            "session_id",
            "cost_usd",
            "five_hour_pct",
            "seven_day_pct",
            "resets_at",
            "at"
        ]
    );
    assert_eq!(file["schema_version"], SCHEMA_VERSION);
    assert_eq!(file["session_id"], "sess-1");
    assert_eq!(file["cost_usd"], 0.42);
    assert_eq!(file["five_hour_pct"], 12.0);
    assert_eq!(file["seven_day_pct"], 7.0);
    let expected = jiff::Timestamp::from_second(RESET_EPOCH)
        .expect("in range")
        .to_string();
    assert_eq!(file["resets_at"], expected);
    assert!(
        file["at"].as_str().is_some_and(|at| at.ends_with('Z')),
        "{file}"
    );
}

#[cfg(unix)]
#[test]
fn the_file_and_its_directories_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let fix = LoopFix::new();
    run(&fix, &[], &payload("sess-1", 1.0, 1.0));
    let mode = |path: &Path| std::fs::metadata(path).expect("stat").permissions().mode() & 0o777;
    let hex = fix.common_dir().join("hex");
    assert_eq!(mode(&hex), 0o700);
    assert_eq!(mode(&hex.join("spend")), 0o700);
    assert_eq!(mode(&spend_path(&fix, "sess-1")), 0o600);
}

#[test]
fn a_later_reading_replaces_the_earlier_one() {
    let fix = LoopFix::new();
    run(&fix, &[], &payload("sess-1", 1.0, 10.0));
    run(&fix, &[], &payload("sess-1", 2.5, 20.0));
    let file = stored(&fix, "sess-1");
    assert_eq!(file["cost_usd"], 2.5);
    assert_eq!(file["five_hour_pct"], 20.0);
    let names = RunDir::open(&fix.common_dir(), false)
        .expect("hex dir")
        .list(&["spend"])
        .expect("list");
    assert_eq!(names, ["sess-1.json"]);
}

#[test]
fn record_writes_the_file_and_prints_nothing() {
    let fix = LoopFix::new();
    let out = run(&fix, &["--record"], &payload("sess-1", 0.5, 5.0));
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout(&out), "");
    assert_eq!(stored(&fix, "sess-1")["cost_usd"], 0.5);
}

#[test]
fn a_missing_session_id_prints_the_line_and_writes_nothing() {
    let fix = LoopFix::new();
    let body = json!({"cost": {"total_cost_usd": 3.0}}).to_string();
    let out = run(&fix, &[], body.as_bytes());
    assert_eq!(out.status.code(), Some(0));
    let line = stdout(&out);
    assert_one_clean_line(&line);
    assert!(line.contains("$3.00"), "{line:?}");
    assert!(line.contains("not recorded"), "{line:?}");
    assert!(!fix.common_dir().join("hex/spend").exists());
    let record = run(&fix, &["--record"], body.as_bytes());
    assert_eq!(record.status.code(), Some(0));
    assert_eq!(stdout(&record), "");
    assert!(!fix.common_dir().join("hex/spend").exists());
}

#[test]
fn oversized_stdin_is_refused_whole_and_still_prints_a_line() {
    let fix = LoopFix::new();
    let padding = "x".repeat(70 * 1024);
    let body = json!({"session_id": "big", "pad": padding}).to_string();
    let out = run(&fix, &[], body.as_bytes());
    assert_eq!(out.status.code(), Some(0));
    assert_one_clean_line(&stdout(&out));
    assert!(!spend_path(&fix, "big").exists());
}

#[test]
fn a_payload_of_exactly_the_cap_is_read() {
    let fix = LoopFix::new();
    let head = r#"{"session_id":"edge","pad":""#;
    let tail = r#""}"#;
    let fill = "x".repeat(64 * 1024 - head.len() - tail.len());
    let body = format!("{head}{fill}{tail}");
    assert_eq!(body.len(), 64 * 1024);
    let out = run(&fix, &["--record"], body.as_bytes());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stored(&fix, "edge")["session_id"], "edge");
}

#[test]
fn control_characters_never_reach_the_line_or_the_file() {
    let fix = LoopFix::new();
    // Raw bell and escape bytes inside a string, and a decoded escape in a second id.
    let raw = b"{\"session_id\":\"se\x07s\x1bs\",\"cost\":{\"total_cost_usd\":0.1}}";
    let out = run(&fix, &[], raw);
    assert_eq!(out.status.code(), Some(0));
    assert_one_clean_line(&stdout(&out));
    assert!(
        !out.stdout
            .iter()
            .any(|b| b.is_ascii_control() && *b != b'\n'),
        "{:?}",
        out.stdout
    );
    assert_eq!(stored(&fix, "sess")["session_id"], "sess");

    let decoded = r#"{"session_id":"a\u001b[2Jb","cost":{"total_cost_usd":0.1}}"#;
    let out = run(&fix, &[], decoded.as_bytes());
    assert_eq!(out.status.code(), Some(0));
    assert_one_clean_line(&stdout(&out));
    let names = RunDir::open(&fix.common_dir(), false)
        .expect("hex dir")
        .list(&["spend"])
        .expect("list");
    assert_eq!(names, ["sess.json"], "a hostile id is never a file name");
}

#[test]
fn a_traversing_session_id_writes_nothing() {
    let fix = LoopFix::new();
    let body = json!({"session_id": "../../escape"}).to_string();
    let out = run(&fix, &[], body.as_bytes());
    assert_eq!(out.status.code(), Some(0));
    assert_one_clean_line(&stdout(&out));
    assert!(!fix.common_dir().join("hex/spend").exists());
    assert!(!fix.common_dir().join("escape.json").exists());
}

#[test]
fn it_never_fails_on_bad_stdin_or_outside_a_repository() {
    let fix = LoopFix::new();
    for bad in [&b"not json"[..], b"", b"[1,2]", b"\xff\xfe"] {
        let out = run(&fix, &[], bad);
        assert_eq!(out.status.code(), Some(0), "{bad:?}");
        assert_one_clean_line(&stdout(&out));
    }
    let bare = tempfile::tempdir().expect("tempdir");
    let out = run_in(bare.path(), &[], &payload("sess-1", 1.0, 1.0));
    assert_eq!(out.status.code(), Some(0));
    let line = stdout(&out);
    assert_one_clean_line(&line);
    assert!(line.contains("$1.00"), "the figures still show: {line:?}");
    assert!(line.contains("not recorded"), "{line:?}");
    assert!(
        !out.stderr.is_empty(),
        "the reason goes to stderr, not the line"
    );
}

#[cfg(unix)]
#[test]
fn a_symlinked_spend_directory_is_not_written_through() {
    let fix = LoopFix::new();
    run(&fix, &[], &payload("sess-1", 1.0, 1.0));
    let spend = fix.common_dir().join("hex/spend");
    let elsewhere = fix.common_dir().join("elsewhere");
    std::fs::create_dir(&elsewhere).expect("dir");
    std::fs::remove_dir_all(&spend).expect("remove");
    std::os::unix::fs::symlink(&elsewhere, &spend).expect("symlink");
    let out = run(&fix, &[], &payload("sess-2", 2.0, 2.0));
    assert_eq!(out.status.code(), Some(0));
    assert_one_clean_line(&stdout(&out));
    assert!(
        std::fs::read_dir(&elsewhere)
            .expect("read")
            .next()
            .is_none(),
        "nothing was written through the link"
    );
}

#[test]
fn reading_returns_the_figures_and_a_small_age() {
    let fix = LoopFix::new();
    run(&fix, &[], &payload("sess-1", 0.42, 12.0));
    let reading = spend::reading(&fix.common_dir(), "sess-1")
        .expect("reads")
        .expect("present");
    assert_eq!(reading.session_id, "sess-1");
    assert_eq!(reading.cost_usd, Some(0.42));
    assert_eq!(reading.five_hour_pct, Some(12.0));
    assert_eq!(reading.seven_day_pct, Some(7.0));
    assert!(reading.age_secs < 60, "{reading:?}");
    assert!(!reading.is_stale());
}

#[test]
fn a_reading_is_absent_for_another_session_and_before_any_write() {
    let fix = LoopFix::new();
    assert_eq!(
        spend::reading(&fix.common_dir(), "sess-1").expect("reads"),
        None
    );
    run(&fix, &[], &payload("sess-1", 1.0, 1.0));
    assert_eq!(
        spend::reading(&fix.common_dir(), "sess-2").expect("reads"),
        None
    );
    let bad = spend::reading(&fix.common_dir(), "../sess-1");
    assert!(matches!(bad, Err(RunDirError::BadId(_))), "{bad:?}");
}

/// Rewrites the reading of `session` so that it was written `minutes` ago.
fn age_by(fix: &LoopFix, session: &str, minutes: i64) {
    let mut file = stored(fix, session);
    let at = jiff::Timestamp::now().as_second() - minutes * 60;
    let stamp = jiff::Timestamp::from_second(at)
        .unwrap_or_else(|error| panic!("a time in range: {error}"))
        .strftime("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    if let Some(object) = file.as_object_mut() {
        object.insert("at".to_owned(), json!(stamp));
    }
    RunDir::open(&fix.common_dir(), true)
        .and_then(|run| {
            run.replace(
                &["spend"],
                &format!("{session}.json"),
                file.to_string().as_bytes(),
            )
        })
        .unwrap_or_else(|error| panic!("the reading is rewritten: {error}"));
}

#[test]
fn a_reading_fifteen_minutes_old_is_stale_and_one_of_fourteen_is_not() {
    let fix = LoopFix::new();
    run(&fix, &[], &payload("sess-1", 1.0, 1.0));
    age_by(&fix, "sess-1", 15);
    let old = spend::reading(&fix.common_dir(), "sess-1")
        .expect("reads")
        .expect("present");
    assert!(old.age_secs >= 15 * 60, "{old:?}");
    assert!(old.is_stale());
    age_by(&fix, "sess-1", 14);
    let fresh = spend::reading(&fix.common_dir(), "sess-1")
        .expect("reads")
        .expect("present");
    assert!(fresh.age_secs >= 14 * 60 && !fresh.is_stale(), "{fresh:?}");
}

#[test]
fn a_file_that_is_not_a_reading_is_an_error_not_a_zero() {
    let fix = LoopFix::new();
    let run_dir = RunDir::open(&fix.common_dir(), true).expect("hex dir");
    run_dir
        .replace(&["spend"], "sess-1.json", b"not json")
        .expect("write");
    let garbage = spend::reading(&fix.common_dir(), "sess-1");
    assert!(
        matches!(garbage, Err(RunDirError::Io { .. })),
        "{garbage:?}"
    );
    let other = json!({"schema_version": SCHEMA_VERSION, "session_id": "other", "at": "2026-12-01T00:00:00Z"});
    run_dir
        .replace(&["spend"], "sess-1.json", other.to_string().as_bytes())
        .expect("write");
    let wrong = spend::reading(&fix.common_dir(), "sess-1");
    assert!(matches!(wrong, Err(RunDirError::Io { .. })), "{wrong:?}");
}
