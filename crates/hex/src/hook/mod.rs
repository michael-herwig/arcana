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
use std::path::Path;
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use clap::Args as ClapArgs;
use serde_json::{Map, Value};

use crate::console::model::HookEvent;
use crate::console::paths;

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
    let input = payload::input(event, &payload)?;
    if !paths::is_safe_component(&input.session_id) {
        return None;
    }
    let common_dir = paths::common_dir(root).ok()?;
    if breaker::is_open(&common_dir, &input.session_id, breaker::now()) {
        return None;
    }
    let chain = session::own_ancestry();
    // At launch the client starts the MCP server and this hook together, so the registration may not exist yet.
    let deadline = Instant::now() + LAUNCH_WAIT;
    let target = loop {
        if let Some(found) = session::find(&common_dir, root, &input.session_id, &chain) {
            break found;
        }
        if event != HookEvent::SessionStart || Instant::now() >= deadline {
            return None;
        }
        thread::park_timeout(LAUNCH_POLL);
    };
    let body = serde_json::to_vec(&input).ok()?;
    let reply = post::post(target.port, &target.hook_secret, &body, post::TOTAL);
    breaker::record(
        &common_dir,
        &input.session_id,
        reply.is_ok(),
        breaker::now(),
    );
    reply.ok().flatten()
}
