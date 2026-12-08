//! The headless `claude -p` driver: argument list, child process with a wall
//! cap, and the stream-json parser.

#![expect(
    dead_code,
    reason = "the probe pipelines that start a session call the rest"
)]

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::project::Project;

/// One headless session.
#[derive(Debug, Clone)]
pub(crate) struct HeadlessRun {
    /// Fixed probe script, sent on stdin: a variadic flag before it would swallow an argument.
    pub(crate) prompt: String,
    /// `--allowedTools` entries; the few tools the probe needs.
    pub(crate) allowed_tools: Vec<String>,
    /// `--max-budget-usd`: the client stops the run past it.
    pub(crate) budget_usd: f64,
    /// Kills the whole process group when the run outlasts it.
    pub(crate) wall_cap: Duration,
    pub(crate) model: Option<String>,
    pub(crate) session_id: Option<String>,
}

/// Why a run could not start or finish.
#[derive(Debug, thiserror::Error)]
pub(crate) enum HeadlessError {
    #[error("invalid headless run: {0}")]
    Invalid(String),
    #[error("{what}: {source}")]
    Io { what: String, source: io::Error },
}

fn io_error(what: impl Into<String>) -> impl FnOnce(io::Error) -> HeadlessError {
    let what = what.into();
    move |source| HeadlessError::Io { what, source }
}

impl HeadlessRun {
    pub(crate) fn new(
        prompt: &str,
        allowed_tools: &[&str],
        budget_usd: f64,
        wall_cap: Duration,
    ) -> Self {
        Self {
            prompt: prompt.to_owned(),
            allowed_tools: allowed_tools.iter().map(|t| (*t).to_owned()).collect(),
            budget_usd,
            wall_cap,
            model: None,
            session_id: None,
        }
    }

    /// The `claude` argument list. Never a bypass mode, never the user setting source.
    ///
    /// # Errors
    ///
    /// No tools, a tool name with a comma (the list is comma-joined), or a
    /// budget that is not a positive number.
    pub(crate) fn args(
        &self,
        mcp_config: &Path,
        debug_file: &Path,
    ) -> Result<Vec<String>, HeadlessError> {
        if self.allowed_tools.is_empty() {
            return Err(HeadlessError::Invalid(
                "--allowedTools needs at least one tool".into(),
            ));
        }
        if let Some(tool) = self.allowed_tools.iter().find(|tool| tool.contains(',')) {
            return Err(HeadlessError::Invalid(format!(
                "tool {tool:?} holds a comma"
            )));
        }
        if !(self.budget_usd.is_finite() && self.budget_usd > 0.0) {
            return Err(HeadlessError::Invalid(format!(
                "budget {} is not a positive number",
                self.budget_usd
            )));
        }
        let mut args: Vec<String> = [
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-hook-events",
            "--setting-sources",
            "project,local",
            "--strict-mcp-config",
            "--mcp-config",
        ]
        .map(str::to_owned)
        .into();
        args.push(mcp_config.to_string_lossy().into_owned());
        args.extend(["--allowedTools".to_owned(), self.allowed_tools.join(",")]);
        args.extend(["--permission-prompts".to_owned(), "none".to_owned()]);
        args.extend(["--max-budget-usd".to_owned(), self.budget_usd.to_string()]);
        args.push("--debug=hooks,mcp".to_owned());
        args.extend([
            "--debug-file".to_owned(),
            debug_file.to_string_lossy().into_owned(),
        ]);
        if let Some(model) = &self.model {
            args.extend(["--model".to_owned(), model.clone()]);
        }
        if let Some(id) = &self.session_id {
            args.extend(["--session-id".to_owned(), id.clone()]);
        }
        Ok(args)
    }

    /// Runs `claude` in the project and parses its stream. The stream and
    /// stderr land in the run directory (`stream.jsonl`, `stderr.log`).
    ///
    /// # Errors
    ///
    /// An invalid run, or a process or file that could not be handled. A run
    /// that fails, times out or exceeds its budget is an `Ok` with the facts.
    pub(crate) fn start(&self, project: &Project) -> Result<HeadlessOutput, HeadlessError> {
        let args = self.args(&project.mcp_json(), &project.debug_log())?;
        let stream_path = project.run_dir().join("stream.jsonl");
        let stderr_path = project.run_dir().join("stderr.log");
        let process = Process {
            program: PathBuf::from("claude"),
            args,
            env: project.claude_env(),
            cwd: project.dir(),
            stdin_text: self.prompt.clone(),
            stdout_path: stream_path.clone(),
            stderr_path: stderr_path.clone(),
            wall_cap: self.wall_cap,
        };
        let exit = run_process(&process).map_err(io_error("cannot run claude"))?;
        let text = fs::read(&stream_path).map_err(io_error("cannot read the stream"))?;
        Ok(HeadlessOutput {
            exit,
            transcript: Transcript::parse(&String::from_utf8_lossy(&text)),
            stream_path,
            stderr_path,
            debug_log: project.debug_log(),
        })
    }
}

/// What a headless run left behind.
#[derive(Debug)]
pub(crate) struct HeadlessOutput {
    pub(crate) exit: Exit,
    pub(crate) transcript: Transcript,
    pub(crate) stream_path: PathBuf,
    pub(crate) stderr_path: PathBuf,
    pub(crate) debug_log: PathBuf,
}

/// A child process with piped-in text and files for its output.
#[derive(Debug, Clone)]
pub(crate) struct Process {
    pub(crate) program: PathBuf,
    pub(crate) args: Vec<String>,
    /// The whole environment: the child inherits nothing else.
    pub(crate) env: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    pub(crate) cwd: PathBuf,
    pub(crate) stdin_text: String,
    pub(crate) stdout_path: PathBuf,
    pub(crate) stderr_path: PathBuf,
    pub(crate) wall_cap: Duration,
}

/// How a [`Process`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Exit {
    /// `None` when killed by a signal, which includes the wall cap.
    pub(crate) code: Option<i32>,
    pub(crate) timed_out: bool,
    pub(crate) wall: Duration,
}

/// Kills the process group on drop, so a panic in the driver leaves no
/// `claude` or hook process behind.
struct GroupGuard(u32);

impl Drop for GroupGuard {
    fn drop(&mut self) {
        kill_group(self.0);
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

/// Runs the process in its own group, feeds it `stdin_text`, and waits at
/// most `wall_cap`. Leftover members of the group (hook processes) are killed
/// when the leader ends.
///
/// # Errors
///
/// The process or one of its files could not be started or created.
pub(crate) fn run_process(process: &Process) -> io::Result<Exit> {
    let mut command = Command::new(&process.program);
    command
        .args(&process.args)
        .env_clear()
        .envs(process.env.iter().map(|(k, v)| (k, v)))
        .current_dir(&process.cwd)
        .stdin(Stdio::piped())
        .stdout(File::create(&process.stdout_path)?)
        .stderr(File::create(&process.stderr_path)?);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let started = Instant::now();
    let mut child = command.spawn()?;
    let guard = GroupGuard(child.id());
    if let Some(mut stdin) = child.stdin.take() {
        // A child that exits before reading its prompt shows in its exit code.
        let _ = stdin.write_all(process.stdin_text.as_bytes());
    }
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(child.wait());
    });
    let (status, timed_out) = match receiver.recv_timeout(process.wall_cap) {
        Ok(status) => (status?, false),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            kill_group(guard.0);
            let reaped = receiver.recv_timeout(Duration::from_secs(10));
            (reaped.map_err(io::Error::other)??, true)
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            return Err(io::Error::other("the wait thread ended without a status"));
        }
    };
    drop(guard);
    Ok(Exit {
        code: status.code(),
        timed_out,
        wall: started.elapsed(),
    })
}

/// One `tool_use` block of an assistant message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToolUse {
    pub(crate) id: String,
    pub(crate) name: String,
    /// Set when a subagent made the call.
    pub(crate) parent_tool_use_id: Option<String>,
}

/// One hook lifecycle line (`--include-hook-events`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HookLine {
    /// `hook_started`, `hook_progress` or `hook_response`.
    pub(crate) subtype: String,
    pub(crate) event: String,
    pub(crate) name: String,
    pub(crate) outcome: Option<String>,
    pub(crate) exit_code: Option<i64>,
}

/// The final `result` line. No result text is kept: a probe records markers only.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Outcome {
    pub(crate) subtype: String,
    pub(crate) is_error: bool,
    pub(crate) cost_usd: Option<f64>,
    pub(crate) duration_ms: Option<u64>,
    pub(crate) num_turns: Option<u64>,
    pub(crate) session_id: Option<String>,
}

impl Outcome {
    /// The client stopped the run at its `--max-budget-usd`.
    pub(crate) fn budget_exceeded(&self) -> bool {
        self.subtype.contains("budget")
    }
}

/// The `system`/`init` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Init {
    pub(crate) session_id: Option<String>,
    pub(crate) model: Option<String>,
    pub(crate) tools: Vec<String>,
    /// `(name, status)` per MCP server.
    pub(crate) mcp_servers: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Event {
    Init(Init),
    Hook(HookLine),
    ToolUse(ToolUse),
    /// `(tool_use_id, is_error)`
    ToolResult(String, bool),
    Result(Outcome),
    /// A line of another type, by its `type`.
    Other(String),
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn blocks<'a>(line: &'a Value, kind: &'a str) -> impl Iterator<Item = &'a Value> {
    line.pointer("/message/content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(move |block| block.get("type").and_then(Value::as_str) == Some(kind))
}

/// The events of one stream-json line; a blank line has none.
///
/// # Errors
///
/// The line is not JSON.
pub(crate) fn parse_line(line: &str) -> Result<Vec<Event>, serde_json::Error> {
    let line = line.trim();
    if line.is_empty() {
        return Ok(Vec::new());
    }
    let value: Value = serde_json::from_str(line)?;
    let kind = text(&value, "type").unwrap_or_default();
    let subtype = text(&value, "subtype").unwrap_or_default();
    let events = match (kind.as_str(), subtype.as_str()) {
        ("system", "init") => vec![Event::Init(Init {
            session_id: text(&value, "session_id"),
            model: text(&value, "model"),
            tools: strings(value.get("tools")),
            mcp_servers: value
                .get("mcp_servers")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|server| {
                    Some((
                        text(server, "name")?,
                        text(server, "status").unwrap_or_default(),
                    ))
                })
                .collect(),
        })],
        ("system", sub) if sub.starts_with("hook_") => vec![Event::Hook(HookLine {
            subtype: sub.to_owned(),
            event: text(&value, "hook_event").unwrap_or_default(),
            name: text(&value, "hook_name").unwrap_or_default(),
            outcome: text(&value, "outcome"),
            exit_code: value.get("exit_code").and_then(Value::as_i64),
        })],
        ("assistant", _) => blocks(&value, "tool_use")
            .map(|block| {
                Event::ToolUse(ToolUse {
                    id: text(block, "id").unwrap_or_default(),
                    name: text(block, "name").unwrap_or_default(),
                    parent_tool_use_id: text(&value, "parent_tool_use_id"),
                })
            })
            .collect(),
        ("user", _) => blocks(&value, "tool_result")
            .map(|block| {
                Event::ToolResult(
                    text(block, "tool_use_id").unwrap_or_default(),
                    block
                        .get("is_error")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                )
            })
            .collect(),
        ("result", _) => vec![Event::Result(Outcome {
            subtype,
            is_error: value
                .get("is_error")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            cost_usd: value.get("total_cost_usd").and_then(Value::as_f64),
            duration_ms: value.get("duration_ms").and_then(Value::as_u64),
            num_turns: value.get("num_turns").and_then(Value::as_u64),
            session_id: text(&value, "session_id"),
        })],
        _ => vec![Event::Other(kind)],
    };
    Ok(events)
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| item.as_str().map(str::to_owned))
        .collect()
}

/// A parsed stream.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Transcript {
    pub(crate) events: Vec<Event>,
    /// Lines that were not JSON.
    pub(crate) bad_lines: usize,
}

impl Transcript {
    pub(crate) fn parse(stream: &str) -> Self {
        let mut transcript = Self::default();
        for line in stream.lines() {
            match parse_line(line) {
                Ok(events) => transcript.events.extend(events),
                Err(_) => transcript.bad_lines += 1,
            }
        }
        transcript
    }

    pub(crate) fn init(&self) -> Option<&Init> {
        self.events.iter().find_map(|event| match event {
            Event::Init(init) => Some(init),
            _ => None,
        })
    }

    /// The last `result` line, if the run got that far.
    pub(crate) fn outcome(&self) -> Option<&Outcome> {
        self.events.iter().rev().find_map(|event| match event {
            Event::Result(outcome) => Some(outcome),
            _ => None,
        })
    }

    pub(crate) fn tool_uses(&self) -> impl Iterator<Item = &ToolUse> {
        self.events.iter().filter_map(|event| match event {
            Event::ToolUse(tool) => Some(tool),
            _ => None,
        })
    }

    /// The hook lifecycle lines of one event, in stream order.
    pub(crate) fn hook_lines<'a>(&'a self, event: &'a str) -> impl Iterator<Item = &'a HookLine> {
        self.events.iter().filter_map(move |e| match e {
            Event::Hook(line) if line.event == event => Some(line),
            _ => None,
        })
    }

    pub(crate) fn cost_usd(&self) -> Option<f64> {
        self.outcome().and_then(|outcome| outcome.cost_usd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INIT: &str = r#"{"type":"system","subtype":"init","session_id":"s-1","model":"m","tools":["Bash","Read","mcp__hex-probe-mcp__probe_wait"],"mcp_servers":[{"name":"hex-probe-mcp","status":"connected"}]}"#;
    const HOOK_STARTED: &str = r#"{"type":"system","subtype":"hook_started","hook_event":"PreToolUse","hook_name":"PreToolUse:Bash","hook_id":"h1"}"#;
    const HOOK_DONE: &str = r#"{"type":"system","subtype":"hook_response","hook_event":"PreToolUse","hook_name":"PreToolUse:Bash","outcome":"success","exit_code":0}"#;
    const TWO_TOOLS: &str = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"ok"},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"true"}},{"type":"tool_use","id":"t2","name":"Read","input":{}}]}}"#;
    const SUB_TOOL: &str = r#"{"type":"assistant","parent_tool_use_id":"t9","message":{"content":[{"type":"tool_use","id":"t3","name":"Bash","input":{}}]}}"#;
    const RESULTS: &str = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","is_error":false},{"type":"tool_result","tool_use_id":"t2","is_error":true}]}}"#;
    const DONE: &str = r#"{"type":"result","subtype":"success","is_error":false,"duration_ms":4200,"num_turns":3,"total_cost_usd":0.0412,"session_id":"s-1","result":"MARKER-7"}"#;
    const BROKE_BUDGET: &str = r#"{"type":"result","subtype":"error_max_budget_usd","is_error":true,"total_cost_usd":0.51}"#;

    fn stream(lines: &[&str]) -> Transcript {
        Transcript::parse(&lines.join("\n"))
    }

    #[test]
    fn the_init_line_gives_tools_and_servers() {
        let transcript = stream(&[INIT]);
        let init = transcript.init().unwrap();
        assert_eq!(init.session_id.as_deref(), Some("s-1"));
        assert_eq!(
            init.tools,
            ["Bash", "Read", "mcp__hex-probe-mcp__probe_wait"]
        );
        assert_eq!(
            init.mcp_servers,
            [("hex-probe-mcp".to_owned(), "connected".to_owned())]
        );
    }

    #[test]
    fn hook_lines_are_grouped_by_event() {
        let transcript = stream(&[HOOK_STARTED, HOOK_DONE]);
        let lines: Vec<_> = transcript.hook_lines("PreToolUse").collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].subtype, "hook_started");
        assert_eq!(lines[1].outcome.as_deref(), Some("success"));
        assert_eq!(lines[1].exit_code, Some(0));
        assert_eq!(transcript.hook_lines("Stop").count(), 0);
    }

    #[test]
    fn tool_uses_and_results_keep_ids_and_the_subagent_parent() {
        let transcript = stream(&[TWO_TOOLS, SUB_TOOL, RESULTS]);
        let uses: Vec<_> = transcript.tool_uses().collect();
        assert_eq!(
            uses.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            ["Bash", "Read", "Bash"]
        );
        assert_eq!(uses[0].parent_tool_use_id, None);
        assert_eq!(uses[2].parent_tool_use_id.as_deref(), Some("t9"));
        let results: Vec<_> = transcript
            .events
            .iter()
            .filter_map(|e| match e {
                Event::ToolResult(id, error) => Some((id.as_str(), *error)),
                _ => None,
            })
            .collect();
        assert_eq!(results, [("t1", false), ("t2", true)]);
    }

    #[test]
    fn the_result_line_gives_cost_and_turns_without_the_text() {
        let transcript = stream(&[INIT, DONE]);
        let outcome = transcript.outcome().unwrap();
        assert_eq!(outcome.subtype, "success");
        assert!(!outcome.is_error && !outcome.budget_exceeded());
        assert_eq!(outcome.num_turns, Some(3));
        assert_eq!(outcome.duration_ms, Some(4200));
        assert_eq!(transcript.cost_usd(), Some(0.0412));
        assert!(!format!("{outcome:?}").contains("MARKER-7"));
    }

    #[test]
    fn a_budget_stop_is_recognised() {
        let transcript = stream(&[BROKE_BUDGET]);
        let outcome = transcript.outcome().unwrap();
        assert!(outcome.is_error && outcome.budget_exceeded());
    }

    #[test]
    fn blank_lines_are_skipped_and_garbage_is_counted() {
        let transcript = Transcript::parse(&format!("\n{INIT}\nnot json\n\n{DONE}\n[1,2]\n"));
        assert_eq!(transcript.bad_lines, 1);
        assert!(transcript.init().is_some() && transcript.outcome().is_some());
        assert_eq!(transcript.events.last(), Some(&Event::Other(String::new())));
    }

    #[test]
    fn a_truncated_stream_has_no_outcome() {
        let transcript = Transcript::parse(&format!("{INIT}\n{{\"type\":\"resu"));
        assert!(transcript.outcome().is_none());
        assert_eq!(transcript.bad_lines, 1);
    }

    fn run() -> HeadlessRun {
        HeadlessRun::new(
            "probe prompt",
            &["Bash(true)", "Read"],
            0.5,
            Duration::from_secs(60),
        )
    }

    fn argv(run: &HeadlessRun) -> Vec<String> {
        run.args(Path::new("/p/.mcp.json"), Path::new("/r/debug.log"))
            .unwrap()
    }

    fn value_of<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        let at = args.iter().position(|a| a == flag)?;
        args.get(at + 1).map(String::as_str)
    }

    #[test]
    fn the_argument_list_carries_the_isolation_flags() {
        let args = argv(&run());
        assert_eq!(value_of(&args, "--setting-sources"), Some("project,local"));
        assert!(args.contains(&"--strict-mcp-config".to_owned()));
        assert_eq!(value_of(&args, "--mcp-config"), Some("/p/.mcp.json"));
        assert_eq!(value_of(&args, "--allowedTools"), Some("Bash(true),Read"));
        assert_eq!(value_of(&args, "--permission-prompts"), Some("none"));
        assert_eq!(value_of(&args, "--max-budget-usd"), Some("0.5"));
        assert_eq!(value_of(&args, "--output-format"), Some("stream-json"));
        assert_eq!(value_of(&args, "--debug-file"), Some("/r/debug.log"));
        for flag in ["-p", "--include-hook-events", "--debug=hooks,mcp"] {
            assert!(args.contains(&flag.to_owned()), "{flag}");
        }
        assert!(
            !args
                .iter()
                .any(|a| a.contains("bypass") || a.contains("dangerously")),
            "{args:?}"
        );
        assert!(
            !args.iter().any(|a| a == "probe prompt"),
            "the prompt goes on stdin"
        );
    }

    #[test]
    fn optional_flags_appear_only_when_set() {
        let mut run = run();
        assert!(
            !argv(&run)
                .iter()
                .any(|a| a == "--model" || a == "--session-id")
        );
        run.model = Some("sonnet".into());
        run.session_id = Some("5b0a3bd5-0000-4000-8000-000000000001".into());
        let args = argv(&run);
        assert_eq!(value_of(&args, "--model"), Some("sonnet"));
        assert_eq!(
            value_of(&args, "--session-id"),
            Some("5b0a3bd5-0000-4000-8000-000000000001")
        );
    }

    #[test]
    fn an_unsafe_run_is_refused_before_a_process_starts() {
        let (mcp, debug) = (Path::new("m"), Path::new("d"));
        let mut bad = run();
        bad.allowed_tools.clear();
        assert!(bad.args(mcp, debug).is_err(), "no tools");
        let mut bad = run();
        bad.allowed_tools = vec!["Bash,Read".into()];
        assert!(bad.args(mcp, debug).is_err(), "comma in a tool");
        for budget in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let mut bad = run();
            bad.budget_usd = budget;
            assert!(bad.args(mcp, debug).is_err(), "budget {budget}");
        }
    }

    #[cfg(unix)]
    mod process {
        use super::*;
        use std::ffi::OsString;

        fn script(
            dir: &Path,
            body: &str,
            cap: Duration,
            env: Vec<(OsString, OsString)>,
        ) -> Process {
            let file = dir.join("fake-claude.sh");
            fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
            Process {
                program: PathBuf::from("/bin/sh"),
                args: vec![file.to_string_lossy().into_owned()],
                env,
                cwd: dir.to_path_buf(),
                stdin_text: "the prompt\n".into(),
                stdout_path: dir.join("out.jsonl"),
                stderr_path: dir.join("err.log"),
                wall_cap: cap,
            }
        }

        #[test]
        fn the_prompt_arrives_on_stdin_and_the_stream_is_captured() {
            let dir = tempfile::tempdir().unwrap();
            let body = format!(
                "read prompt\nprintf '%s\\n' '{INIT}'\nprintf '{{\"type\":\"result\",\"subtype\":\"success\",\"num_turns\":1,\"total_cost_usd\":0.01,\"result\":\"%s\"}}\\n' \"$prompt\"\necho warn >&2"
            );
            let process = script(dir.path(), &body, Duration::from_secs(20), Vec::new());
            let exit = run_process(&process).unwrap();
            assert_eq!((exit.code, exit.timed_out), (Some(0), false));
            let transcript = Transcript::parse(&fs::read_to_string(&process.stdout_path).unwrap());
            assert!(transcript.init().is_some());
            assert_eq!(transcript.cost_usd(), Some(0.01));
            assert_eq!(fs::read_to_string(&process.stderr_path).unwrap(), "warn\n");
        }

        #[test]
        fn the_child_sees_only_the_environment_it_was_given() {
            let dir = tempfile::tempdir().unwrap();
            let env = vec![("HEX_PROBE_X".into(), "1".into())];
            let body = "printf '%s|%s' \"${HEX_PROBE_X-unset}\" \"${HOME-unset}\"";
            let process = script(dir.path(), body, Duration::from_secs(20), env);
            run_process(&process).unwrap();
            assert_eq!(fs::read_to_string(&process.stdout_path).unwrap(), "1|unset");
        }

        #[test]
        fn a_run_past_the_wall_cap_is_killed_and_flagged() {
            let dir = tempfile::tempdir().unwrap();
            let path = std::env::var_os("PATH").unwrap_or_default();
            let process = script(
                dir.path(),
                "sleep 60",
                Duration::from_millis(500),
                vec![("PATH".into(), path)],
            );
            let exit = run_process(&process).unwrap();
            assert!(exit.timed_out);
            assert_eq!(exit.code, None);
            assert!(exit.wall < Duration::from_secs(20), "{:?}", exit.wall);
        }
    }
}
