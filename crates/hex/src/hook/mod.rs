//! `hex hook <event>`: the command-hook path to the session console. It reads
//! the hook payload on stdin, answers on stdout with one JSON object or
//! nothing, and never fails a session: every error prints nothing and exits 0.
//! The `idle-wait` event is not built: the idle probe chose `wait_call`, and
//! grim's hook launcher cannot pass exit 2 through. It takes the quiet path:
//! exit 0, no output.

mod breaker;
mod payload;
mod post;
mod session;

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use clap::Args as ClapArgs;
use serde_json::{Map, Value};

use crate::console::model::HookEvent;
use crate::console::paths;
use crate::git;

/// Largest hook payload read from stdin.
const STDIN_MAX: u64 = 1 << 20;

/// How long a launch `SessionStart` waits for the concurrently spawned server to register.
const LAUNCH_WAIT: Duration = Duration::from_millis(2500);
/// Pause between lookups while waiting.
const LAUNCH_POLL: Duration = Duration::from_millis(100);

/// Arguments of `hex hook`.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// A client event name such as `PostToolBatch`.
    #[arg(value_name = "EVENT")]
    pub event: String,
}

/// Runs `hex hook` for the project at `root` and returns the exit code: always success.
pub fn run(args: &Args, root: &Path) -> ExitCode {
    if let Some(answer) = attempt(args, root) {
        let mut line = Value::Object(answer).to_string();
        line.push('\n');
        // A closed stdout leaves the client with no answer, which is what a failed hook gives anyway.
        let _ = io::stdout().write_all(line.as_bytes());
    }
    ExitCode::SUCCESS
}

fn attempt(args: &Args, root: &Path) -> Option<Map<String, Value>> {
    let event: HookEvent = serde_json::from_value(Value::String(args.event.clone())).ok()?;
    let mut raw = Vec::new();
    io::stdin().take(STDIN_MAX).read_to_end(&mut raw).ok()?;
    let Value::Object(payload) = serde_json::from_slice(&raw).ok()? else {
        return None;
    };
    let (payload, enveloped) = unwrap_envelope(payload);
    let input = payload::input(event, &payload)?;
    // Under grim a matcher cannot bind a source, so the launch entry sees every SessionStart and picks here.
    // `clear` and `compact` are reported by the mcp_tool entries; an unknown source is not a launch either.
    if event == HookEvent::SessionStart && !is_launch_source(&input.source) {
        return Some(Map::new());
    }
    if !paths::is_safe_component(&input.session_id) {
        return None;
    }
    // Grim's launcher changes directory before it runs us, so `root` may not be the project:
    // the payload's `cwd` is the second place to look.
    let cwd = (!input.cwd.is_empty()).then(|| {
        let cwd = Path::new(&input.cwd);
        git::toplevel(cwd).unwrap_or_else(|| cwd.to_path_buf())
    });
    let projects: Vec<(PathBuf, PathBuf)> = [Some(root.to_path_buf()), cwd]
        .into_iter()
        .flatten()
        .filter_map(|dir| Some((paths::common_dir(&dir).ok()?, dir)))
        .filter(|(common, _)| !breaker::is_open(common, &input.session_id, breaker::now()))
        .collect();
    if projects.is_empty() {
        return None;
    }
    let chain = session::own_ancestry();
    // At launch the client starts the MCP server and this hook together, so the registration may not exist yet.
    let deadline = Instant::now() + LAUNCH_WAIT;
    let (common_dir, target) = loop {
        let found = projects.iter().find_map(|(common, dir)| {
            let found = session::find(common, dir, &input.session_id, &chain)?;
            Some((common, found))
        });
        if let Some(found) = found {
            break found;
        }
        if event != HookEvent::SessionStart || Instant::now() >= deadline {
            return None;
        }
        thread::park_timeout(LAUNCH_POLL);
    };
    let body = serde_json::to_vec(&input).ok()?;
    let reply = post::post(target.port, &target.hook_secret, &body, post::TOTAL);
    breaker::record(common_dir, &input.session_id, reply.is_ok(), breaker::now());
    let answer = reply.ok().flatten()?;
    Some(if enveloped {
        grim_answer(answer)
    } else {
        answer
    })
}

/// True for the sources that start a session: `startup` and `resume`. An absent source counts as
/// `startup`, so a payload without one (the direct route) still launches.
fn is_launch_source(source: &str) -> bool {
    matches!(source, "" | "startup" | "resume")
}

/// The client payload of a grim envelope (its `raw` member), with the envelope's own `session_id`
/// and `session_source` filling what the client payload lacks; any other object is returned as it is.
fn unwrap_envelope(envelope: Map<String, Value>) -> (Map<String, Value>, bool) {
    let Some(Value::Object(mut raw)) = envelope.get("raw").cloned() else {
        return (envelope, false);
    };
    if !envelope.contains_key("schema") {
        return (envelope, false);
    }
    for (from, to) in [("session_id", "session_id"), ("session_source", "source")] {
        if let Some(value @ Value::String(_)) = envelope.get(from)
            && raw
                .get(to)
                .is_none_or(|have| have.as_str().is_none_or(str::is_empty))
        {
            raw.insert(to.to_owned(), value.clone());
        }
    }
    (raw, true)
}

/// Grim's handler answer for a client-native `answer`: `context` and `user_message`, since grim
/// ignores `hookSpecificOutput` and `systemMessage` and writes the client's own fields itself.
fn grim_answer(answer: Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    let context = answer
        .get("hookSpecificOutput")
        .and_then(|specific| specific.get("additionalContext"));
    if let Some(context) = context {
        out.insert("context".to_owned(), context.clone());
    }
    if let Some(message) = answer.get("systemMessage") {
        out.insert("user_message".to_owned(), message.clone());
    }
    if out.is_empty() { answer } else { out }
}
