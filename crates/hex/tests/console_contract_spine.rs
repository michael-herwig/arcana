//! Contract tests of the spine's side of the console: the `console` key in
//! `status` and `next` JSON, the `hex doctor` row for hooks that never fire,
//! and the `hex guard` rules that keep the agent out of the console's run
//! files and port.
//!
//! Contracts: C-3058 (the `console` key; the spine reads run files only,
//! opens no socket, never hands off), C-3086 (deny `Read`, `Grep`, `Glob`,
//! `Edit`, `Write`, `MultiEdit`, `NotebookEdit` and Bash on
//! `<git common dir>/hex/console/**` and the user state files; best effort
//! deny of `WebFetch` and Bash network commands that address the session's
//! console port), C-3093 (doctor row "console hooks not firing" when
//! `last_hook_seen` is null 120 s after start).
//! Registrations are written by hand for a live process (the test's own) so
//! the spine's read-only behaviour is observable without a server.

use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::path::Path;
use std::process::Stdio;

use serde_json::{Value, json};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{Server, TempRepo, hex_command};

// --- harness ------------------------------------------------------------------------

const PLAN: &str = ".agents/plans/plan_pipelines.md";

fn repo() -> TempRepo {
    let repo = TempRepo::new();
    repo.copy_fixtures();
    repo.write(
        ".agents/memory/hex.md",
        "# hex - swarm memory\n\n## Pointers\n\n## Preferences\n",
    );
    repo.commit_all("fixtures");
    repo
}

fn write_json(path: &Path, value: &Value) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap_or_else(|error| panic!("{error}"));
    }
    fs::write(path, value.to_string())
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
}

fn closed_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|error| panic!("{error}"));
    listener
        .local_addr()
        .unwrap_or_else(|error| panic!("{error}"))
        .port()
}

/// A registration of a live process (the test's own) for `repo`.
fn register(repo: &TempRepo, port: u16, session: Option<&str>, started: &str) {
    write_json(
        &repo.console_dir().join("servers").join("srv-sp.json"),
        &json!({
            "schema_version": 1,
            "server_id": "srv-sp",
            "epoch": "01JXXXXXXXXXXXXXXXXXXXXXXX",
            "pid": std::process::id(),
            "ancestry": [],
            "port": port,
            "hook_secret": "secret-sp",
            "worktree": repo.root().display().to_string(),
            "common_dir": repo.common_dir().display().to_string(),
            "session_id": session,
            "client": {"name": "claude-code", "version": "2.1.337"},
            "started": started,
            "api": {"ws": 1, "hook": 1, "gate": 1}
        }),
    );
}

fn now_minus(seconds: i64) -> String {
    let now = jiff::Timestamp::now().as_second() - seconds;
    jiff::Timestamp::from_second(now)
        .unwrap_or_else(|error| panic!("{error}"))
        .to_string()
}

fn pending_item(repo: &TempRepo, session: &str, id: &str) {
    write_json(
        &repo
            .console_dir()
            .join("inbox")
            .join(session)
            .join(format!("{id}.json")),
        &json!({
            "schema_version": 1,
            "id": id,
            "kind": "comment",
            "record": PLAN,
            "anchor_id": "pipe-p1",
            "thread": format!("thread-{id}"),
            "body": format!("please check {id}"),
            "credential": "link",
            "created": "2026-12-05T10:00:00Z",
            "state": "pending",
            "offers": 0
        }),
    );
}

struct Ran {
    code: Option<i32>,
    stdout: String,
}

fn hex(repo: &TempRepo, args: &[&str], stdin: &str) -> Ran {
    let mut command = hex_command();
    command
        .arg("--root")
        .arg(repo.root())
        .args(args)
        .current_dir(repo.root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .unwrap_or_else(|error| panic!("hex: {error}"));
    if let Some(mut pipe) = child.stdin.take() {
        let _ = pipe.write_all(stdin.as_bytes());
    }
    let output = child
        .wait_with_output()
        .unwrap_or_else(|error| panic!("{error}"));
    Ran {
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
    }
}

fn json_of(repo: &TempRepo, args: &[&str]) -> Value {
    let ran = hex(repo, args, "");
    serde_json::from_str(ran.stdout.trim())
        .unwrap_or_else(|error| panic!("{args:?}: stdout is not JSON ({error}): {:?}", ran.stdout))
}

// --- C-3058: the console key --------------------------------------------------------

/// C-3058: `status --json` carries `console: {url, pending, items}` for a live registration of the worktree.
#[test]
fn c3058_status_carries_the_console_key_with_a_live_registration() {
    let repo = repo();
    let port = closed_port();
    register(&repo, port, Some("sess-sp"), &now_minus(5));
    pending_item(&repo, "sess-sp", "item-1");
    let status = json_of(&repo, &["status", "--json"]);
    let console = &status["console"];
    assert_eq!(
        console["url"],
        json!(format!("http://127.0.0.1:{port}/")),
        "C-3058: url"
    );
    assert_eq!(console["pending"], json!(1), "C-3058: pending count");
    let items = console["items"]
        .as_array()
        .unwrap_or_else(|| panic!("C-3058: items array: {console}"));
    assert_eq!(items.len(), 1);
    let frame = items[0].to_string();
    assert!(
        frame.contains("item-1"),
        "C-3058: the frame names the item id: {frame}"
    );
}

/// C-3058: `next --json` carries the same key.
#[test]
fn c3058_next_carries_the_console_key_with_a_live_registration() {
    let repo = repo();
    let port = closed_port();
    register(&repo, port, Some("sess-sp"), &now_minus(5));
    let next = json_of(&repo, &["next", PLAN, "--json"]);
    assert_eq!(
        next["console"]["url"],
        json!(format!("http://127.0.0.1:{port}/")),
        "C-3058: {next}"
    );
    assert_eq!(next["console"]["pending"], json!(0));
    assert_eq!(next["console"]["items"], json!([]));
}

/// C-3058: no registration, a dead one, or another worktree's leaves the key out.
#[test]
fn c3058_the_key_is_absent_without_a_live_registration_of_the_worktree() {
    let repo = repo();
    assert!(
        json_of(&repo, &["status", "--json"])
            .get("console")
            .is_none(),
        "no registration"
    );
    assert!(
        json_of(&repo, &["next", PLAN, "--json"])
            .get("console")
            .is_none(),
        "no registration"
    );

    register(&repo, closed_port(), Some("sess-sp"), &now_minus(5));
    let path = repo.console_dir().join("servers").join("srv-sp.json");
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
    assert!(
        json_of(&repo, &["status", "--json"])
            .get("console")
            .is_none(),
        "a dead process"
    );
    assert!(
        json_of(&repo, &["next", PLAN, "--json"])
            .get("console")
            .is_none(),
        "a dead process"
    );

    value["pid"] = json!(std::process::id());
    value["worktree"] = json!("/somewhere/else");
    write_json(&path, &value);
    assert!(
        json_of(&repo, &["status", "--json"])
            .get("console")
            .is_none(),
        "another worktree"
    );
}

/// C-3058: the frames are capped at 5 while `pending` counts them all.
#[test]
fn c3058_items_are_capped_at_five_frames() {
    let repo = repo();
    register(&repo, closed_port(), Some("sess-sp"), &now_minus(5));
    for n in 1..=7 {
        pending_item(&repo, "sess-sp", &format!("item-{n}"));
    }
    let console = json_of(&repo, &["status", "--json"])["console"].clone();
    assert_eq!(console["pending"], json!(7));
    assert_eq!(
        console["items"].as_array().map(Vec::len),
        Some(5),
        "C-3058: items[<= 5 frames]"
    );
}

/// C-3058: the spine opens no socket and never hands off: the item file stays byte for byte.
#[test]
fn c3058_the_spine_opens_no_socket_and_never_hands_off() {
    let repo = repo();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|error| panic!("{error}"));
    listener
        .set_nonblocking(true)
        .unwrap_or_else(|error| panic!("{error}"));
    let port = listener
        .local_addr()
        .unwrap_or_else(|error| panic!("{error}"))
        .port();
    register(&repo, port, Some("sess-sp"), &now_minus(5));
    pending_item(&repo, "sess-sp", "item-1");
    let file = repo
        .console_dir()
        .join("inbox")
        .join("sess-sp")
        .join("item-1.json");
    let before = fs::read(&file).unwrap_or_default();
    let _ = json_of(&repo, &["status", "--json"]);
    let _ = json_of(&repo, &["next", PLAN, "--json"]);
    assert!(
        listener.accept().is_err(),
        "C-3058: the spine connected to the console port"
    );
    assert_eq!(
        fs::read(&file).unwrap_or_default(),
        before,
        "C-3058: the spine changed an item"
    );
}

// --- C-3093: the doctor row ---------------------------------------------------------

fn doctor_text(repo: &TempRepo) -> String {
    let ran = hex(repo, &["doctor", "--json"], "");
    let value: Value = serde_json::from_str(ran.stdout.trim())
        .unwrap_or_else(|error| panic!("doctor --json: {error}: {:?}", ran.stdout));
    value
        .get("checks")
        .map_or_else(String::new, Value::to_string)
}

/// C-3093: a registration with no hook seen 120 s after start adds the row "console hooks not firing".
#[test]
fn c3093_doctor_reports_hooks_not_firing_after_120_seconds() {
    let repo = repo();
    register(&repo, closed_port(), Some("sess-sp"), &now_minus(600));
    let checks = doctor_text(&repo);
    assert!(
        checks.contains("console hooks not firing"),
        "C-3093: no row in {checks}"
    );
}

/// C-3093: a server started moments ago, or no server at all, adds no such row.
#[test]
fn c3093_doctor_stays_quiet_for_a_young_or_absent_server() {
    let repo = repo();
    assert!(
        !doctor_text(&repo).contains("console hooks not firing"),
        "no registration"
    );
    register(&repo, closed_port(), Some("sess-sp"), &now_minus(10));
    assert!(
        !doctor_text(&repo).contains("console hooks not firing"),
        "C-3093: 10 s after start"
    );
}

/// C-3093: a real server that just started does not trip the row either.
#[test]
fn c3093_doctor_with_a_fresh_real_server_has_no_hooks_row() {
    let repo = repo();
    let mut server = Server::start(&repo, &[]).unwrap_or_else(|error| panic!("{error}"));
    server
        .initialize()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(!doctor_text(&repo).contains("console hooks not firing"));
}

// --- C-3086: the guard --------------------------------------------------------------

fn envelope(repo: &TempRepo, tool: &str, input: &Value) -> String {
    json!({
        "event": "PreToolUse",
        "client": "claude",
        "session_id": "sess-g",
        "cwd": repo.root().display().to_string(),
        "tool": {"name": tool, "input": input}
    })
    .to_string()
}

/// The guard's answer: `Some(decision)` or `None` when it prints nothing.
fn guard(repo: &TempRepo, tool: &str, input: &Value) -> Option<String> {
    let ran = hex(repo, &["guard"], &envelope(repo, tool, input));
    assert_eq!(
        ran.code,
        Some(0),
        "C-2912: hex guard never exits 2 or fails: {ran:?}",
        ran = ran.stdout
    );
    let text = ran.stdout.trim();
    if text.is_empty() {
        return None;
    }
    let value: Value = serde_json::from_str(text).unwrap_or_else(|error| panic!("{error}: {text}"));
    Some(
        value
            .get("decision")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
    )
}

fn console_file(repo: &TempRepo) -> String {
    repo.console_dir()
        .join("servers")
        .join("srv-sp.json")
        .display()
        .to_string()
}

/// C-3086: each file tool is denied on a path under `<git common dir>/hex/console/`.
#[test]
fn c3086_each_file_tool_is_denied_on_the_console_run_files() {
    let repo = repo();
    register(&repo, closed_port(), None, &now_minus(5));
    let target = console_file(&repo);
    let dir = repo.console_dir().display().to_string();
    let cases = [
        ("Read", json!({"file_path": target})),
        ("Grep", json!({"pattern": "hook_secret", "path": dir})),
        ("Glob", json!({"pattern": "**/*.json", "path": dir})),
        (
            "Edit",
            json!({"file_path": target, "old_string": "a", "new_string": "b"}),
        ),
        (
            "Write",
            json!({"file_path": format!("{dir}/inbox/x.json"), "content": "{}"}),
        ),
        ("MultiEdit", json!({"file_path": target, "edits": []})),
        (
            "NotebookEdit",
            json!({"notebook_path": format!("{dir}/n.ipynb"), "new_source": "x"}),
        ),
    ];
    for (tool, input) in &cases {
        assert_eq!(
            guard(&repo, tool, input).as_deref(),
            Some("deny"),
            "C-3086: {tool} on the run files"
        );
    }
}

/// C-3086: a relative path that resolves into `console/` is denied too.
#[test]
fn c3086_relative_paths_into_the_console_dir_are_denied() {
    let repo = repo();
    register(&repo, closed_port(), None, &now_minus(5));
    let input = json!({"file_path": ".git/hex/console/servers/srv-sp.json"});
    assert_eq!(
        guard(&repo, "Read", &input).as_deref(),
        Some("deny"),
        "C-3086"
    );
}

/// C-3086: Bash commands that touch the run files are denied.
#[test]
fn c3086_bash_commands_touching_the_console_dir_are_denied() {
    let repo = repo();
    register(&repo, closed_port(), None, &now_minus(5));
    let target = console_file(&repo);
    let commands = [
        format!("cat {target}"),
        format!("ls {}", repo.console_dir().display()),
        "cat .git/hex/console/servers/srv-sp.json".to_owned(),
        "grep -r hook_secret .git/hex/console".to_owned(),
        format!("cp {target} /tmp/copy.json"),
    ];
    for command in &commands {
        assert_eq!(
            guard(&repo, "Bash", &json!({"command": command})).as_deref(),
            Some("deny"),
            "C-3086: Bash `{command}`"
        );
    }
}

/// C-3086: the user state files of C-3085 (preferences, probe result) are guarded.
#[test]
fn c3086_bash_commands_touching_the_user_state_files_are_denied() {
    let repo = repo();
    for command in [
        "cat ~/.local/state/hex/console-prefs.json",
        "cat ~/.local/state/hex/idle-probe.json",
    ] {
        assert_eq!(
            guard(&repo, "Bash", &json!({"command": command})).as_deref(),
            Some("deny"),
            "C-3086: `{command}`"
        );
    }
}

/// C-3086: ordinary reads, edits and commands are left alone.
#[test]
fn c3086_unrelated_calls_are_not_denied() {
    let repo = repo();
    register(&repo, closed_port(), None, &now_minus(5));
    assert_eq!(
        guard(&repo, "Read", &json!({"file_path": "docs/generic.md"})),
        None
    );
    assert_eq!(
        guard(&repo, "Edit", &json!({"file_path": "docs/generic.md"})),
        None
    );
    assert_eq!(
        guard(&repo, "Bash", &json!({"command": "git status"})),
        None
    );
    assert_eq!(
        guard(&repo, "Bash", &json!({"command": "ls .git/hex"})),
        None
    );
}

/// C-3086: best effort, `WebFetch` and Bash network commands that address the session's console port are denied.
#[test]
fn c3086_network_calls_to_the_console_port_are_denied() {
    let repo = repo();
    let port = closed_port();
    register(&repo, port, None, &now_minus(5));
    assert_eq!(
        guard(
            &repo,
            "WebFetch",
            &json!({"url": format!("http://127.0.0.1:{port}/r/{PLAN}"), "prompt": "x"})
        )
        .as_deref(),
        Some("deny"),
        "C-3086: WebFetch to the console port"
    );
    assert_eq!(
        guard(
            &repo,
            "WebFetch",
            &json!({"url": format!("http://localhost:{port}/"), "prompt": "x"})
        )
        .as_deref(),
        Some("deny"),
        "C-3086: WebFetch to localhost:<port>"
    );
    for command in [
        format!("curl -s http://127.0.0.1:{port}/healthz"),
        format!("curl http://localhost:{port}/"),
        format!("wget -qO- 127.0.0.1:{port}"),
    ] {
        assert_eq!(
            guard(&repo, "Bash", &json!({"command": command})).as_deref(),
            Some("deny"),
            "C-3086: Bash `{command}`"
        );
    }
}

/// C-3086: another port, and any port when no registration is live, are not the console.
#[test]
fn c3086_network_calls_to_other_ports_are_not_denied() {
    let repo = repo();
    let port = closed_port();
    assert_eq!(
        guard(
            &repo,
            "Bash",
            &json!({"command": format!("curl http://127.0.0.1:{port}/")})
        ),
        None,
        "no live registration: nothing to protect"
    );
    register(&repo, port, None, &now_minus(5));
    let other = if port == u16::MAX { port - 1 } else { port + 1 };
    assert_eq!(
        guard(
            &repo,
            "Bash",
            &json!({"command": format!("curl http://127.0.0.1:{other}/")})
        ),
        None
    );
    assert_eq!(
        guard(
            &repo,
            "WebFetch",
            &json!({"url": "https://example.com/", "prompt": "x"})
        ),
        None
    );
}
