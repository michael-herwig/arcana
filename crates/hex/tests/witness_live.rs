//! Live probe of what a headless client sends the `UserPromptSubmit` hook for
//! the turn it starts itself when a background command ends, and whether the
//! console writes a witness file for it.
//!
//! The test is `#[ignore]`d and starts a paid session: run it with
//! `HEX_PROBE_LIVE=1 HEX_PROBE_SCRATCH=<absolute dir> cargo test -p hex --test
//! witness_live -- --ignored --exact notification_turn_payload_recorded`. It
//! needs `claude` and `git` on `PATH`. The client's own stored login is used
//! in place and never read, copied or printed.
//!
//! A command hook in a throwaway project copies each `UserPromptSubmit`
//! payload to a file. After the session, each payload is piped through the
//! built `hex hook UserPromptSubmit` to a console of its own, which is the
//! path a real session takes; the witness directory then shows which turns
//! left a file. The result is one JSON object on stdout and in
//! `<scratch>/witness_live_result.json`; it holds payload key names, flags
//! and the cost, never prompt text.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use hex::console::paths;
use serde_json::{Value, json};

#[path = "probes/live/mod.rs"]
mod live;

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{Server, TempRepo, hex_command};
use live::headless::{Event, HeadlessRun, Transcript, parse_line};
use live::project::{is_nesting_marker, require_tools, scrub_env};

/// Spend cap of the one session, as the client's own `--max-budget-usd`.
const BUDGET_USD: f64 = 1.5;
/// Wall cap of the whole session; the process group is killed past it.
const WALL: Duration = Duration::from_secs(300);
/// How long a turn of the session may take to end.
const TURN_WAIT: Duration = Duration::from_secs(120);
/// How long the client gets to start a turn of its own after the first ends.
const NOTIFICATION_WAIT: Duration = Duration::from_secs(45);

const BACKGROUND_PROMPT: &str = "Run `sleep 3` in the background with the Bash tool (set \
    run_in_background to true), then end your turn at once with the single word started.";
const CONTROL_PROMPT: &str = "Reply with the single word done. Call no tool.";

/// Openings of the wrappers the console treats as machine turns, as listed
/// beside its writer. The recorded flag is this copy's; the witness file is
/// the console's own verdict.
const WRAPPER_TAGS: [&str; 8] = [
    "<task-notification",
    "<system-reminder",
    "<local-command-caveat",
    "<local-command-stdout",
    "<command-name",
    "<command-message",
    "<cross-session-message",
    "<teammate-message",
];

fn must<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

fn some<T>(option: Option<T>, what: &str) -> T {
    option.unwrap_or_else(|| panic!("{what}"))
}

fn user_message(text: &str) -> String {
    json!({"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": text}]}})
        .to_string()
}

// --- the client session -------------------------------------------------------------

/// One headless `claude` session fed turn by turn on stdin; the process group
/// is killed when the session drops.
struct Session {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    log: Vec<String>,
    results: usize,
    deadline: Instant,
}

impl Session {
    fn start(
        project: &Path,
        debug: &Path,
        env: &[(std::ffi::OsString, std::ffi::OsString)],
    ) -> Self {
        let mcp = project.join(".mcp.json");
        must(
            fs::write(&mcp, r#"{"mcpServers":{}}"#),
            "the empty MCP config",
        );
        let mut run = HeadlessRun::new("", &["Bash(sleep:*)", "Bash(sleep *)"], BUDGET_USD, WALL);
        run.model = Some("haiku".to_owned());
        let mut args = must(run.args(&mcp, debug), "the argument list");
        args.extend(["--input-format".to_owned(), "stream-json".to_owned()]);
        let stderr = must(
            File::create(debug.with_file_name("stderr.log")),
            "stderr log",
        );
        let mut command = Command::new("claude");
        command
            .args(&args)
            .env_clear()
            .envs(env.iter().map(|(key, value)| (key, value)))
            .current_dir(project)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(stderr);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let started = Instant::now();
        let mut child = must(command.spawn(), "claude starts");
        let stdin = child.stdin.take();
        let stdout = some(child.stdout.take(), "claude has a stdout pipe");
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            stdin,
            lines,
            log: Vec::new(),
            results: 0,
            deadline: started + WALL,
        }
    }

    fn send(&mut self, text: &str) {
        let stdin = some(self.stdin.as_mut(), "stdin is open");
        must(
            writeln!(stdin, "{}", user_message(text)).and_then(|()| stdin.flush()),
            "writing to claude",
        );
    }

    /// Reads stream lines until `count` `result` lines have come. `false`
    /// when `within` runs out first, which is no error for a turn that may
    /// never start; a closed stream or the wall cap fails the test.
    fn wait_results(&mut self, count: usize, within: Duration) -> bool {
        let limit = (Instant::now() + within).min(self.deadline);
        while self.results < count {
            let left = limit.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(line) => {
                    let events = parse_line(&line).unwrap_or_default();
                    self.results += events
                        .iter()
                        .filter(|event| matches!(event, Event::Result(_)))
                        .count();
                    self.log.push(line);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    assert!(Instant::now() < self.deadline, "the wall cap ran out");
                    return false;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    panic!("claude ended after {} results", self.results)
                }
            }
        }
        true
    }

    fn transcript(&self) -> Transcript {
        Transcript::parse(&self.log.join("\n"))
    }

    /// True when a stream line shows a command started with `run_in_background`.
    fn started_background(&self) -> bool {
        self.log.iter().any(|line| {
            line.contains("\"type\":\"tool_use\"") && line.contains("\"run_in_background\":true")
        })
    }

    /// Ends the input and waits for the client to exit within the wall cap.
    fn finish(&mut self) {
        self.stdin = None;
        loop {
            let left = self.deadline.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(line) => self.log.push(line),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => panic!("claude outlived the wall cap"),
            }
        }
        let _ = self.child.wait();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        kill_group(self.child.id());
        let _ = self.child.wait();
    }
}

#[cfg(unix)]
fn kill_group(pid: u32) {
    // Best effort: the group may already be gone, which is the goal state.
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .output();
}

#[cfg(not(unix))]
fn kill_group(pid: u32) {
    // Best effort: the tree may already be gone, which is the goal state.
    let _ = Command::new("taskkill")
        .args(["/F", "/T", "/PID", &pid.to_string()])
        .output();
}

// --- the payloads -------------------------------------------------------------------

/// The captured payload files, in the order they were written.
fn captured(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    files.sort();
    files
}

/// The element name a prompt opens with when it starts with a tag.
fn opening_tag(prompt: &str) -> Option<String> {
    let rest = prompt.trim_start().strip_prefix('<')?;
    let end = rest
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(rest.len());
    rest.get(..end).map(str::to_owned)
}

fn holds_wrapper(prompt: &str) -> bool {
    WRAPPER_TAGS.iter().any(|tag| prompt.contains(tag))
        || prompt
            .lines()
            .any(|line| line.trim_start().starts_with("[SYSTEM NOTIFICATION"))
}

fn witness_names(repo: &TempRepo) -> BTreeSet<String> {
    fs::read_dir(paths::witness_dir(&repo.common_dir()))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect()
}

/// What one captured payload showed, after it went through `hex hook` to the console.
fn replay(repo: &TempRepo, payload_file: &Path) -> Value {
    let raw = must(fs::read(payload_file), "a payload file reads");
    let payload: Value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
    let mut keys: Vec<&str> = payload
        .as_object()
        .into_iter()
        .flat_map(|map| map.keys().map(String::as_str))
        .collect();
    keys.sort_unstable();
    let prompt = payload
        .get("prompt")
        .and_then(Value::as_str)
        .unwrap_or_default();

    let before = witness_names(repo);
    let mut hook = must(
        hex_command()
            .args(["hook", "UserPromptSubmit"])
            .current_dir(repo.root())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn(),
        "hex hook starts",
    );
    let mut input = some(hook.stdin.take(), "hook stdin");
    must(input.write_all(&raw), "the payload reaches the hook");
    drop(input);
    must(hook.wait(), "hex hook ends");
    let written = witness_names(repo).difference(&before).count();

    json!({
        "hook_fired": true,
        "payload_keys": keys,
        "prompt_present": !prompt.is_empty(),
        "prompt_wrapper": holds_wrapper(prompt),
        "prompt_opening_tag": opening_tag(prompt),
        "witness_written": written > 0,
    })
}

fn turn_record(repo: &TempRepo, name: &str, payloads: &[PathBuf]) -> Value {
    let seen: Vec<Value> = payloads.iter().map(|file| replay(repo, file)).collect();
    json!({"turn": name, "hook_fired": !seen.is_empty(), "payloads": seen})
}

// --- the probe ----------------------------------------------------------------------

#[test]
#[ignore = "starts a paid client session: needs HEX_PROBE_LIVE=1 and HEX_PROBE_SCRATCH"]
fn notification_turn_payload_recorded() {
    let scratch = live::require_opt_in();
    must(require_tools(&["claude", "git"]), "the tools are on PATH");
    must(fs::create_dir_all(&scratch), "the scratch directory");

    let repo = TempRepo::new();
    repo.copy_fixtures();
    repo.commit_all("fixtures");
    let _console = must(Server::start(&repo, &[]), "the console starts");

    let run = must(
        tempfile::Builder::new()
            .prefix("hex-witness-live-")
            .tempdir_in(&scratch),
        "the run directory",
    );
    let project = run.path().join("project");
    let capture = run.path().join("capture");
    for dir in [project.join(".claude"), capture.clone()] {
        must(fs::create_dir_all(&dir), "a run directory");
    }
    let command = format!("cat > \"{}/$(date +%s%N).json\"", capture.display());
    let settings = json!({"hooks": {"UserPromptSubmit": [
        {"hooks": [{"type": "command", "command": command, "timeout": 10}]}
    ]}});
    must(
        fs::write(project.join(".claude/settings.json"), settings.to_string()),
        "the project settings",
    );

    let env = scrub_env(std::env::vars_os(), is_nesting_marker, &[]);
    let mut session = Session::start(&project, &run.path().join("debug.log"), &env);

    session.send(BACKGROUND_PROMPT);
    assert!(session.wait_results(1, TURN_WAIT), "the first turn ended");
    let after_first = captured(&capture).len();

    let notification_turn = session.wait_results(2, NOTIFICATION_WAIT);
    let after_notification = captured(&capture).len();

    session.send(CONTROL_PROMPT);
    let control_ended = session.wait_results(session.results + 1, TURN_WAIT);
    let payloads = captured(&capture);
    session.finish();

    let transcript = session.transcript();
    let cost = transcript.cost_usd();
    let background = session.started_background();

    let turns = [
        turn_record(&repo, "typed_background", &payloads[..after_first]),
        turn_record(
            &repo,
            "notification",
            &payloads[after_first..after_notification],
        ),
        turn_record(&repo, "control", &payloads[after_notification..]),
    ];
    let result = json!({
        "probe": "notification_turn_payload_recorded",
        "model": "haiku",
        "background_command_started": background,
        "notification_turn": if notification_turn { "arrived" } else { "untested" },
        "control_turn_ended": control_ended,
        "results_seen": session.results,
        "total_cost_usd": cost,
        "turns": turns,
    });
    let text = must(serde_json::to_string_pretty(&result), "the result renders");
    println!("{text}");
    must(
        fs::write(scratch.join("witness_live_result.json"), &text),
        "the result file",
    );

    assert!(
        turns[2]["hook_fired"] == json!(true),
        "the control turn fired no UserPromptSubmit hook"
    );
}
