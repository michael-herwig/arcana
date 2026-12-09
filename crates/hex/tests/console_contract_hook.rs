//! Contract tests of `hex hook <event>`, the command-hook path to the session
//! console, and of the idle waiter `hex hook idle-wait`.
//!
//! Contracts: C-3043 (session file lookup, same-worktree and ancestry
//! binding, hook secret, 1 s total timeout, breaker, exit 0 and empty stdout
//! on every failure, stdout one JSON object or nothing), C-3055 I1 (the
//! `asyncRewake` idle waiter, asserted only when `chosen` says so), C-005.
//! A fake loopback server stands in for the session server where a test needs
//! to see the request; the real `hex mcp` serves the end-to-end tests.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{Server, TempRepo, hex_command, idle_probe_chosen};

// --- fake session server ---------------------------------------------------------------

#[derive(Clone)]
enum Mode {
    Reply {
        status: u16,
        body: String,
    },
    /// Read the request, never answer: the hook's total timeout must fire.
    Silent,
    /// Read the request, close without an answer.
    Close,
}

struct Request {
    line: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

struct Fake {
    port: u16,
    seen: Receiver<Request>,
    count: Arc<AtomicUsize>,
}

impl Fake {
    fn start(mode: Mode) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|error| panic!("{error}"));
        let port = listener
            .local_addr()
            .unwrap_or_else(|error| panic!("{error}"))
            .port();
        let (tx, seen) = mpsc::channel();
        let count = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&count);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (tx, mode, counter) = (tx.clone(), mode.clone(), Arc::clone(&counter));
                thread::spawn(move || handle(stream, &mode, &tx, &counter));
            }
        });
        Self { port, seen, count }
    }

    fn next_request(&self, wait: Duration) -> Option<Request> {
        self.seen.recv_timeout(wait).ok()
    }
}

fn handle(mut stream: TcpStream, mode: &Mode, tx: &mpsc::Sender<Request>, counter: &AtomicUsize) {
    let Ok(clone) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(clone);
    let mut line = String::new();
    if reader.read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let mut headers = Vec::new();
    let mut length = 0_usize;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).unwrap_or(0) == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((key, value)) = header.trim().split_once(':') {
            if key.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().unwrap_or(0);
            }
            headers.push((key.trim().to_owned(), value.trim().to_owned()));
        }
    }
    let mut body = vec![0_u8; length];
    let _ = reader.read_exact(&mut body);
    counter.fetch_add(1, Ordering::SeqCst);
    let _ = tx.send(Request {
        line: line.trim().to_owned(),
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    });
    match mode {
        Mode::Reply { status, body } => {
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
        Mode::Silent => thread::park_timeout(Duration::from_secs(15)),
        Mode::Close => {}
    }
}

fn reply(body: &Value) -> Mode {
    Mode::Reply {
        status: 200,
        body: body.to_string(),
    }
}

// --- run files -------------------------------------------------------------------------

fn write_json(path: &Path, value: &Value) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap_or_else(|error| panic!("{error}"));
    }
    fs::write(path, value.to_string())
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
}

/// A registration of a live process (the test's own) at `port`.
fn register(repo: &TempRepo, server_id: &str, port: u16, session: Option<&str>, ancestry: &Value) {
    write_json(
        &repo
            .console_dir()
            .join("servers")
            .join(format!("{server_id}.json")),
        &json!({
            "schema_version": 1,
            "server_id": server_id,
            "epoch": "01JXXXXXXXXXXXXXXXXXXXXXXX",
            "pid": std::process::id(),
            "ancestry": ancestry,
            "port": port,
            "hook_secret": format!("secret-of-{server_id}"),
            "worktree": repo.root().display().to_string(),
            "common_dir": repo.common_dir().display().to_string(),
            "session_id": session,
            "client": null,
            "started": "2026-12-05T10:00:00Z",
            "api": {"ws": 1, "hook": 1, "gate": 1}
        }),
    );
}

fn lock_session(repo: &TempRepo, session: &str, server_id: &str) {
    write_json(
        &repo
            .console_dir()
            .join("sessions")
            .join(format!("{session}.json")),
        &json!({"schema_version": 1, "server_id": server_id}),
    );
}

// --- running the hook ------------------------------------------------------------------

struct Ran {
    code: Option<i32>,
    stdout: String,
    stderr: String,
    elapsed: Duration,
}

fn run_hook(repo: &TempRepo, args: &[&str], stdin: &str) -> Ran {
    let mut command = hex_command();
    command
        .arg("--root")
        .arg(repo.root())
        .arg("hook")
        .args(args)
        .current_dir(repo.root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let started = Instant::now();
    let mut child = command
        .spawn()
        .unwrap_or_else(|error| panic!("hex hook: {error}"));
    let pid = child.id();
    if let Some(mut pipe) = child.stdin.take() {
        let _ = pipe.write_all(stdin.as_bytes());
    }
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    match rx.recv_timeout(Duration::from_secs(20)) {
        Ok(Ok(output)) => Ran {
            code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            elapsed: started.elapsed(),
        },
        other => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!(
                "C-3043: hex hook did not finish within 20 s: {:?}",
                other.map(|_| ())
            );
        }
    }
}

fn payload(repo: &TempRepo, session: &str, event: &str) -> String {
    json!({
        "session_id": session,
        "hook_event_name": event,
        "cwd": repo.root().display().to_string(),
        "tool_name": "Edit",
        "tool_use_id": "toolu_1",
        "tool_input": {"file_path": "/work/notes.md", "command": "ls -l"},
        "agent_id": ""
    })
    .to_string()
}

/// C-3043: success, or any failure, prints nothing or one JSON object and exits 0.
fn assert_quiet_success(ran: &Ran, why: &str) {
    assert_eq!(
        ran.code,
        Some(0),
        "C-3043: exit 0 {why}: stderr {:?}",
        ran.stderr
    );
    assert_eq!(ran.stdout, "", "C-3043: empty stdout {why}");
}

fn repo() -> TempRepo {
    let repo = TempRepo::new();
    repo.copy_fixtures();
    repo.commit_all("fixtures");
    repo
}

// --- C-3043: lookup and posting --------------------------------------------------------

/// C-3043: the session file names the server; the hook posts to `/hook/v1/ingest` with the secret and prints the answer.
#[test]
fn c3043_session_file_binds_post_secret_and_answer() {
    let repo = repo();
    let answer = json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "additionalContext": "hello"}});
    let fake = Fake::start(reply(&answer));
    register(&repo, "srv-a", fake.port, Some("sess-a"), &json!([]));
    lock_session(&repo, "sess-a", "srv-a");
    let ran = run_hook(
        &repo,
        &["PreToolUse"],
        &payload(&repo, "sess-a", "PreToolUse"),
    );
    assert_eq!(ran.code, Some(0), "stderr {:?}", ran.stderr);
    let printed: Value = serde_json::from_str(ran.stdout.trim()).unwrap_or_else(|error| {
        panic!(
            "C-3043: stdout is one JSON object ({error}): {:?}",
            ran.stdout
        )
    });
    assert_eq!(printed, answer, "C-3043: prints the server's answer");
    let request = fake
        .next_request(Duration::from_secs(2))
        .unwrap_or_else(|| panic!("C-3043: no request reached the server"));
    assert_eq!(request.line, "POST /hook/v1/ingest HTTP/1.1");
    assert_eq!(
        request.header("X-Hex-Hook"),
        Some("secret-of-srv-a"),
        "C-3043: the hook secret header"
    );
    let body: Value = serde_json::from_str(&request.body)
        .unwrap_or_else(|error| panic!("{error}: {}", request.body));
    assert_eq!(body["v"], json!(1));
    assert_eq!(body["event"], json!("PreToolUse"));
    assert_eq!(body["session_id"], json!("sess-a"));
    assert_eq!(body["tool_name"], json!("Edit"), "C-3041: tool_name");
    assert_eq!(body["tool_use_id"], json!("toolu_1"));
    assert_eq!(
        body["path"],
        json!("/work/notes.md"),
        "C-3041: path from tool_input.file_path"
    );
    assert_eq!(
        body["command"],
        json!("ls -l"),
        "C-3041: command from tool_input.command"
    );
}

/// C-3043: with no session file, the only live registration of the same worktree with no session is bound.
#[test]
fn c3043_without_a_session_file_the_only_sessionless_registration_binds() {
    let repo = repo();
    let fake = Fake::start(reply(&json!({})));
    register(&repo, "srv-only", fake.port, None, &json!([]));
    let ran = run_hook(
        &repo,
        &["PostToolBatch"],
        &payload(&repo, "sess-new", "PostToolBatch"),
    );
    assert_eq!(ran.code, Some(0));
    let request = fake
        .next_request(Duration::from_secs(2))
        .unwrap_or_else(|| panic!("C-3043: the sessionless registration was not used"));
    assert_eq!(request.header("X-Hex-Hook"), Some("secret-of-srv-only"));
}

/// A launch `SessionStart` waits for a server that registers after the hook started, then prints the link output.
#[test]
fn a_launch_session_start_waits_for_a_late_registration_and_prints_the_answer() {
    let repo = repo();
    let answer = json!({
        "systemMessage": "hex console: http://127.0.0.1:1/",
        "hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": "Call hex_console_wait now"}
    });
    let fake = Fake::start(reply(&answer));
    let (port, root, common, console) = (
        fake.port,
        repo.root().display().to_string(),
        repo.common_dir().display().to_string(),
        repo.console_dir(),
    );
    let late = thread::spawn(move || {
        thread::park_timeout(Duration::from_millis(700));
        write_json(
            &console.join("servers").join("srv-late.json"),
            &json!({
                "schema_version": 1, "server_id": "srv-late", "epoch": "01JXXXXXXXXXXXXXXXXXXXXXXX",
                "pid": std::process::id(), "ancestry": [], "port": port, "hook_secret": "s",
                "worktree": root, "common_dir": common, "session_id": null, "client": null,
                "started": "2026-12-05T10:00:00Z", "api": {"ws": 1, "hook": 1, "gate": 1}
            }),
        );
    });
    let ran = run_hook(
        &repo,
        &["SessionStart"],
        &payload(&repo, "sess-launch", "SessionStart"),
    );
    late.join().unwrap_or_else(|_| panic!("writer thread"));
    assert_eq!(ran.code, Some(0), "stderr {:?}", ran.stderr);
    let printed: Value = serde_json::from_str(ran.stdout.trim())
        .unwrap_or_else(|error| panic!("one JSON object ({error}): {:?}", ran.stdout));
    assert_eq!(printed, answer);
}

/// The answer the console server gives a launch `SessionStart`, in the client's native shape.
fn launch_answer() -> Value {
    json!({
        "systemMessage": "hex console: http://127.0.0.1:1/",
        "hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": "Call hex_console_wait now"}
    })
}

/// A `SessionStart` payload as the client sends it; `source` is left out when `None`.
fn session_start_payload(repo: &TempRepo, source: Option<&str>) -> Value {
    let mut payload: Value = serde_json::from_str(&payload(repo, "sess-src", "SessionStart"))
        .unwrap_or_else(|error| panic!("payload: {error}"));
    if let (Some(source), Some(map)) = (source, payload.as_object_mut()) {
        map.insert("source".to_owned(), json!(source));
    }
    payload
}

/// The same payload inside grim's handler envelope: the client's bytes sit in `raw`.
fn grim_envelope(client: &Value, source: &str) -> String {
    json!({
        "schema": 1, "event": "SessionStart", "native_event": "SessionStart", "client": "claude",
        "scope": "project", "hook": "hex-console-hooks/session-start-launch", "tier": "observer",
        "cwd": client["cwd"], "session_id": client["session_id"], "correlation_id": "c-1",
        "tool": null, "raw": client, "session_source": source
    })
    .to_string()
}

/// Runs the launch hook for `stdin` against a live fake server and returns the run and what it posted.
fn launch(stdin: &dyn Fn(&TempRepo) -> String) -> (Ran, Option<Value>) {
    let repo = repo();
    let fake = Fake::start(reply(&launch_answer()));
    register(&repo, "srv-launch", fake.port, None, &json!([]));
    let ran = run_hook(&repo, &["SessionStart"], &stdin(&repo));
    let posted = fake
        .next_request(Duration::from_millis(300))
        .and_then(|request| serde_json::from_str(&request.body).ok());
    (ran, posted)
}

fn printed(ran: &Ran) -> Value {
    assert_eq!(ran.code, Some(0), "stderr {:?}", ran.stderr);
    serde_json::from_str(ran.stdout.trim())
        .unwrap_or_else(|error| panic!("one JSON object ({error}): {:?}", ran.stdout))
}

/// Under grim the source is in the envelope's `raw`: `startup` and `resume` launch and answer in grim's shape.
#[test]
fn a_grim_envelope_with_startup_or_resume_launches_and_answers_in_grim_shape() {
    for source in ["startup", "resume"] {
        let (ran, posted) =
            launch(&|repo| grim_envelope(&session_start_payload(repo, Some(source)), source));
        assert_eq!(
            printed(&ran),
            json!({
                "context": "Call hex_console_wait now",
                "user_message": "hex console: http://127.0.0.1:1/"
            }),
            "{source}"
        );
        let posted = posted.unwrap_or_else(|| panic!("{source}: the server got no request"));
        assert_eq!(posted["session_id"], json!("sess-src"), "{source}");
        assert_eq!(posted["source"], json!(source), "{source}");
    }
}

/// `clear` and `compact` are reported by the `mcp_tool` entries: no launch, no request, `{}`.
#[test]
fn a_grim_envelope_with_clear_or_compact_prints_an_empty_object_and_posts_nothing() {
    for source in ["clear", "compact", "bogus"] {
        let (ran, posted) =
            launch(&|repo| grim_envelope(&session_start_payload(repo, Some(source)), source));
        assert_eq!(printed(&ran), json!({}), "{source}");
        assert!(posted.is_none(), "{source}: the server was posted to");
    }
}

/// The envelope's `session_source` stands in when the client payload lacks `source`.
#[test]
fn an_envelope_source_fills_in_for_a_client_payload_without_one() {
    let (ran, posted) =
        launch(&|repo| grim_envelope(&session_start_payload(repo, None), "compact"));
    assert_eq!(printed(&ran), json!({}));
    assert!(posted.is_none());
}

/// Without grim the client's payload is on stdin and the answer stays client-native; no `source` counts as `startup`.
#[test]
fn a_direct_claude_payload_keeps_the_native_answer() {
    for source in [Some("startup"), Some("resume"), None] {
        let (ran, _) = launch(&|repo| session_start_payload(repo, source).to_string());
        assert_eq!(printed(&ran), launch_answer(), "{source:?}");
    }
    for source in ["clear", "compact", "bogus"] {
        let (ran, posted) = launch(&|repo| session_start_payload(repo, Some(source)).to_string());
        assert_eq!(printed(&ran), json!({}), "{source}");
        assert!(posted.is_none(), "{source}");
    }
}

/// A launch `SessionStart` with no server gives up quietly inside its wait.
#[test]
fn a_launch_session_start_without_a_server_is_quiet_after_a_bounded_wait() {
    let repo = repo();
    let ran = run_hook(
        &repo,
        &["SessionStart"],
        &payload(&repo, "sess-none", "SessionStart"),
    );
    assert_quiet_success(&ran, "without a server");
    assert!(ran.elapsed < Duration::from_secs(6), "{:?}", ran.elapsed);
}

/// C-3043: several sessionless registrations and no shared ancestry: bind none, print nothing.
#[test]
fn c3043_several_registrations_without_shared_ancestry_bind_none() {
    let repo = repo();
    let first = Fake::start(reply(&json!({"decision": "block", "reason": "x"})));
    let second = Fake::start(reply(&json!({"decision": "block", "reason": "x"})));
    register(&repo, "srv-1", first.port, None, &json!([]));
    register(&repo, "srv-2", second.port, None, &json!([]));
    let ran = run_hook(&repo, &["Stop"], &payload(&repo, "sess-x", "Stop"));
    assert_quiet_success(&ran, "when the server cannot be chosen");
    assert!(
        first.next_request(Duration::from_millis(300)).is_none(),
        "C-3043: server 1 was posted to"
    );
    assert!(
        second.next_request(Duration::from_millis(300)).is_none(),
        "C-3043: server 2 was posted to"
    );
}

/// The start time of `pid` in seconds since the epoch, from `/proc` (100 ticks per second).
#[cfg(target_os = "linux")]
fn proc_start_time(pid: u32) -> u64 {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    let after = stat.rsplit_once(')').map_or("", |(_, rest)| rest);
    let ticks: u64 = after
        .split_whitespace()
        .nth(19)
        .and_then(|field| field.parse().ok())
        .unwrap_or(0);
    let boot: u64 = fs::read_to_string("/proc/stat")
        .unwrap_or_default()
        .lines()
        .find_map(|line| line.strip_prefix("btime "))
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(0);
    boot + ticks.div_euclid(100)
}

/// C-3043: of several sessionless registrations, the one whose ancestry shares the nearest common ancestor with the hook wins.
#[cfg(target_os = "linux")]
#[test]
fn c3043_ancestry_picks_the_registration_sharing_the_hooks_ancestor() {
    let repo = repo();
    let mine = Fake::start(reply(&json!({})));
    let other = Fake::start(reply(&json!({})));
    let me = std::process::id();
    register(
        &repo,
        "srv-mine",
        mine.port,
        None,
        &json!([{"pid": me, "start_time": proc_start_time(me)}]),
    );
    register(&repo, "srv-other", other.port, None, &json!([]));
    let ran = run_hook(
        &repo,
        &["PostToolBatch"],
        &payload(&repo, "sess-y", "PostToolBatch"),
    );
    assert_eq!(ran.code, Some(0));
    let request = mine
        .next_request(Duration::from_secs(2))
        .unwrap_or_else(|| panic!("C-3043: the registration sharing the ancestor was not chosen"));
    assert_eq!(request.header("X-Hex-Hook"), Some("secret-of-srv-mine"));
    assert!(
        other.next_request(Duration::from_millis(300)).is_none(),
        "C-3043: the other server was posted to"
    );
}

/// C-3043: a registration whose process is gone is ignored.
#[test]
fn c3043_a_dead_registration_is_ignored() {
    let repo = repo();
    let fake = Fake::start(reply(&json!({"decision": "block", "reason": "x"})));
    register(&repo, "srv-dead", fake.port, None, &json!([]));
    let path = repo.console_dir().join("servers").join("srv-dead.json");
    let mut value: Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap_or_default()).unwrap_or_default();
    let mut gone = hex_command()
        .arg("--version")
        .spawn()
        .unwrap_or_else(|error| panic!("{error}"));
    let pid = gone.id();
    let _ = gone.wait();
    value["pid"] = json!(pid);
    write_json(&path, &value);
    let ran = run_hook(&repo, &["Stop"], &payload(&repo, "sess-z", "Stop"));
    assert_quiet_success(&ran, "for a dead registration");
    assert!(
        fake.next_request(Duration::from_millis(300)).is_none(),
        "C-3043: a dead server was posted to"
    );
}

// --- C-3043: every failure is quiet -----------------------------------------------------

/// C-3043: no registration, bad input, an unknown event: exit 0, empty stdout.
#[test]
fn c3043_local_failures_print_nothing_and_exit_zero() {
    let repo = repo();
    let good = payload(&repo, "sess-q", "PostToolBatch");
    assert_quiet_success(
        &run_hook(&repo, &["PostToolBatch"], &good),
        "without a registration",
    );
    assert_quiet_success(&run_hook(&repo, &["PostToolBatch"], ""), "on empty stdin");
    assert_quiet_success(
        &run_hook(&repo, &["PostToolBatch"], "not json"),
        "on a non-JSON payload",
    );
    assert_quiet_success(
        &run_hook(&repo, &["PostToolBatch"], "[1,2]"),
        "on a non-object payload",
    );
    assert_quiet_success(
        &run_hook(&repo, &["NoSuchEvent"], &good),
        "for an unknown event",
    );
}

/// C-3043: a server answering 401, 500, garbage, an array, an empty object, or closing the connection prints nothing.
#[test]
fn c3043_server_failures_print_nothing_and_exit_zero() {
    let cases = [
        (
            "a 401",
            Mode::Reply {
                status: 401,
                body: r#"{"error":{"class":"unauthorized"}}"#.into(),
            },
        ),
        (
            "a 500",
            Mode::Reply {
                status: 500,
                body: "boom".into(),
            },
        ),
        (
            "garbage",
            Mode::Reply {
                status: 200,
                body: "<html>nope".into(),
            },
        ),
        (
            "an array",
            Mode::Reply {
                status: 200,
                body: "[1]".into(),
            },
        ),
        (
            "an empty object",
            Mode::Reply {
                status: 200,
                body: "{}".into(),
            },
        ),
        (
            "an empty body",
            Mode::Reply {
                status: 200,
                body: String::new(),
            },
        ),
        ("a closed connection", Mode::Close),
    ];
    for (label, mode) in cases {
        let repo = repo();
        let fake = Fake::start(mode);
        register(&repo, "srv-f", fake.port, Some("sess-f"), &json!([]));
        lock_session(&repo, "sess-f", "srv-f");
        let ran = run_hook(
            &repo,
            &["UserPromptSubmit"],
            &payload(&repo, "sess-f", "UserPromptSubmit"),
        );
        assert_quiet_success(&ran, label);
    }
}

/// C-3043: total timeout 1 s: a server that never answers cannot hold the hook.
#[test]
fn c3043_a_silent_server_hits_the_total_timeout() {
    let repo = repo();
    let fake = Fake::start(Mode::Silent);
    register(&repo, "srv-s", fake.port, Some("sess-s"), &json!([]));
    lock_session(&repo, "sess-s", "srv-s");
    let ran = run_hook(
        &repo,
        &["PostToolBatch"],
        &payload(&repo, "sess-s", "PostToolBatch"),
    );
    assert_quiet_success(&ran, "after the timeout");
    assert!(
        ran.elapsed >= Duration::from_millis(800),
        "C-3043: gave up after only {:?}",
        ran.elapsed
    );
    assert!(
        ran.elapsed < Duration::from_millis(4_000),
        "C-3043: total timeout 1 s, took {:?}",
        ran.elapsed
    );
}

/// C-3043: a refused connection returns at once (connect timeout 300 ms).
#[test]
fn c3043_a_closed_port_fails_fast() {
    let repo = repo();
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|error| panic!("{error}"));
        listener
            .local_addr()
            .unwrap_or_else(|error| panic!("{error}"))
            .port()
    };
    register(&repo, "srv-c", port, Some("sess-c"), &json!([]));
    lock_session(&repo, "sess-c", "srv-c");
    let ran = run_hook(
        &repo,
        &["PostToolBatch"],
        &payload(&repo, "sess-c", "PostToolBatch"),
    );
    assert_quiet_success(&ran, "on a refused connection");
    assert!(
        ran.elapsed < Duration::from_millis(2_000),
        "took {:?}",
        ran.elapsed
    );
}

/// C-3043: after 2 consecutive failures the hook skips the server for 30 s and writes a breaker file under `console/sessions/<session_id>/`.
#[test]
fn c3043_the_breaker_opens_after_two_failures() {
    let repo = repo();
    let fake = Fake::start(Mode::Close);
    register(&repo, "srv-b", fake.port, Some("sess-b"), &json!([]));
    lock_session(&repo, "sess-b", "srv-b");
    for round in 1..=3 {
        let ran = run_hook(
            &repo,
            &["PostToolBatch"],
            &payload(&repo, "sess-b", "PostToolBatch"),
        );
        assert_quiet_success(&ran, &format!("in round {round}"));
    }
    assert!(fake.next_request(Duration::from_secs(1)).is_some());
    assert!(fake.next_request(Duration::from_secs(1)).is_some());
    assert!(
        fake.next_request(Duration::from_millis(500)).is_none(),
        "C-3043: a third call reached the server while the breaker was open"
    );
    assert_eq!(
        fake.count.load(Ordering::SeqCst),
        2,
        "C-3043: exactly 2 attempts before the breaker"
    );
    let breaker = repo.console_dir().join("sessions").join("sess-b");
    let files = fs::read_dir(&breaker).map_or(0, |dir| dir.flatten().count());
    assert!(
        files >= 1,
        "C-3043: a breaker file under {}",
        breaker.display()
    );
}

// --- C-3043 end to end against the real server -------------------------------------------

/// C-3043, C-3088: a real `hex mcp` bound by its first `hex_hook_ingest` call is found by session id; stdout is one JSON object or nothing.
#[test]
fn c3043_real_server_found_by_session_file() {
    let repo = repo();
    let mut server = Server::start(&repo, &[]).unwrap_or_else(|error| panic!("{error}"));
    server
        .initialize()
        .unwrap_or_else(|error| panic!("{error}"));
    let bound = server
        .rpc(
            "tools/call",
            &json!({"name": "hex_hook_ingest", "arguments": {
                "v": 1, "event": "UserPromptSubmit", "session_id": "sess-real", "prompt_id": "p1", "prompt": "hi"
            }}),
        )
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(bound.get("error").is_none(), "{bound}");
    let lock = repo.console_dir().join("sessions").join("sess-real.json");
    assert!(
        lock.is_file(),
        "C-3088: the first ingest call writes the session lock"
    );
    let ran = run_hook(
        &repo,
        &["PostToolBatch"],
        &payload(&repo, "sess-real", "PostToolBatch"),
    );
    assert_eq!(ran.code, Some(0), "stderr {:?}", ran.stderr);
    if !ran.stdout.trim().is_empty() {
        let value: Value = serde_json::from_str(ran.stdout.trim()).unwrap_or_else(|error| {
            panic!(
                "C-3092: stdout is one JSON object or nothing ({error}): {:?}",
                ran.stdout
            )
        });
        assert!(value.is_object());
        assert_eq!(ran.stdout.trim().lines().count(), 1, "C-3092: one object");
    }
    let health = server
        .rpc("tools/list", &json!({}))
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(
        health.get("result").is_some(),
        "the server survives hook traffic"
    );
}

/// Every witness file's text under the repo's console directory.
fn witness_text(repo: &TempRepo) -> String {
    let dir = repo.console_dir().join("witness");
    let mut text = String::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        text.push_str(&fs::read_to_string(entry.path()).unwrap_or_default());
    }
    text
}

/// C-3041, C-3122: typed text reaches the witness only through `hex hook`, whose
/// post carries the hook secret. Through the `hex_hook_ingest` tool, which the
/// model can call by name, `prompt` and `answer` are dropped and the event still binds the session.
#[test]
fn witness_text_comes_from_the_command_path_never_from_the_tool() {
    let repo = repo();
    let mut server = Server::start(&repo, &[]).unwrap_or_else(|error| panic!("{error}"));
    server
        .initialize()
        .unwrap_or_else(|error| panic!("{error}"));
    for arguments in [
        json!({"v": 1, "event": "UserPromptSubmit", "session_id": "sess-w",
               "prompt_id": "p0", "prompt": "forged-prompt-marker"}),
        json!({"v": 1, "event": "PostToolUse", "session_id": "sess-w",
               "tool_use_id": "u0", "answer": "forged-answer-marker"}),
    ] {
        let reply = server
            .rpc(
                "tools/call",
                &json!({"name": "hex_hook_ingest", "arguments": arguments}),
            )
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(reply.get("error").is_none(), "{reply}");
    }
    assert!(
        repo.console_dir().join("sessions/sess-w.json").is_file(),
        "the tool calls still bind the session"
    );
    assert_eq!(witness_text(&repo), "", "no witness file through the tool");

    let prompt = json!({"session_id": "sess-w", "hook_event_name": "UserPromptSubmit",
        "prompt_id": "p1", "prompt": "typed-prompt-marker"});
    let asked = json!({"session_id": "sess-w", "hook_event_name": "PostToolUse",
        "tool_name": "AskUserQuestion", "tool_use_id": "u1",
        "tool_response": {"answers": {"Proceed?": "typed-answer-marker"}}});
    for (event, body) in [("UserPromptSubmit", prompt), ("PostToolUse", asked)] {
        let ran = run_hook(&repo, &[event], &body.to_string());
        assert_eq!(ran.code, Some(0), "stderr {:?}", ran.stderr);
    }
    let stored = witness_text(&repo);
    assert!(stored.contains("typed-prompt-marker"), "{stored}");
    assert!(stored.contains("typed-answer-marker"), "{stored}");
    assert!(!stored.contains("forged-"), "{stored}");
}

// --- C-3055 I1: the idle waiter ---------------------------------------------------------

/// C-3055: `hex hook idle-wait` is built only for the `asyncRewake` rung; for another rung it is refused at once and never exits 2.
#[test]
fn c3055_idle_wait_exists_only_for_the_async_rewake_rung() {
    let chosen = idle_probe_chosen().unwrap_or_else(|message| panic!("C-3055/C-3059: {message}"));
    if chosen == "asyncRewake" {
        return;
    }
    let repo = repo();
    let ran = run_hook(&repo, &["idle-wait"], &payload(&repo, "sess-i", "Stop"));
    assert_ne!(
        ran.code,
        Some(2),
        "C-3055: exit 2 wakes a session, only rung I1 may use it (chosen `{chosen}`)"
    );
    assert_eq!(ran.stdout, "", "C-3043: empty stdout");
    assert!(
        ran.elapsed < Duration::from_secs(5),
        "C-3055: no waiting for an unbuilt rung, took {:?}",
        ran.elapsed
    );
}

/// C-3055 I1: with nothing pending the waiter stays up, and a newer waiter for the same session makes the older exit 0.
#[test]
fn c3055_i1_a_newer_waiter_replaces_the_older_one() {
    let chosen = idle_probe_chosen().unwrap_or_else(|message| panic!("C-3055/C-3059: {message}"));
    if chosen != "asyncRewake" {
        return;
    }
    let repo = repo();
    let mut server = Server::start(&repo, &[]).unwrap_or_else(|error| panic!("{error}"));
    server
        .initialize()
        .unwrap_or_else(|error| panic!("{error}"));
    let _ = server
        .rpc(
            "tools/call",
            &json!({"name": "hex_hook_ingest", "arguments": {
                "v": 1, "event": "UserPromptSubmit", "session_id": "sess-w", "prompt_id": "p1", "prompt": "hi"
            }}),
        )
        .unwrap_or_else(|error| panic!("{error}"));
    let spawn = || {
        let mut command = hex_command();
        command
            .arg("--root")
            .arg(repo.root())
            .args(["hook", "idle-wait"])
            .current_dir(repo.root())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().unwrap_or_else(|error| panic!("{error}"));
        if let Some(mut pipe) = child.stdin.take() {
            let _ = pipe.write_all(payload(&repo, "sess-w", "Stop").as_bytes());
        }
        child
    };
    let mut older = spawn();
    thread::park_timeout(Duration::from_millis(500));
    assert!(
        matches!(older.try_wait(), Ok(None)),
        "C-3055: the waiter waits while nothing is pending"
    );
    let mut newer = spawn();
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Ok(Some(status)) = older.try_wait() {
            break Some(status);
        }
        if Instant::now() > deadline {
            break None;
        }
        thread::park_timeout(Duration::from_millis(20));
    };
    let newer_still_waits = matches!(newer.try_wait(), Ok(None));
    let _ = newer.kill();
    let _ = older.kill();
    let _ = newer.wait();
    let _ = older.wait();
    let status = status.unwrap_or_else(|| panic!("C-3055: the older waiter did not exit"));
    assert_eq!(
        status.code(),
        Some(0),
        "C-3055: one waiter per session, the older exits 0"
    );
    assert!(newer_still_waits, "C-3055: the newer waiter keeps waiting");
}
