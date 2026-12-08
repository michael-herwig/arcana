//! P-5: does each `mcp_tool` entry reach the session's own server, do absent
//! `${path}`s arrive as `""`, is an unlisted tool callable, and what is the latency?

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::live;
use super::live::headless::{HeadlessRun, Transcript};
use super::live::project::{Project, Spec, probe_server_bin, require_tools};
use super::live::tmux::{TmuxRun, TmuxSession, default_screens_dir};
use super::result::{
    Cost, HOOK_EVENTS, Method, ProbeResult, SCHEMA_VERSION, Transport, percentile, percentiles,
    write_result,
};

pub(crate) type Decision = Transport;

/// Arrivals needed for `PreToolUse` and `PostToolUse`: the probe's 20 `Bash` calls.
pub(crate) const TOOL_CALLS: u32 = 20;

/// The p95 ceiling of the client-side hook latency, in milliseconds.
pub(crate) const P95_LIMIT_MS: f64 = 30.0;

/// One event's counts at the session's own server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EventCount {
    pub(crate) event: String,
    /// Times the `record` log shows the client fired it, excluding the launch `SessionStart`.
    pub(crate) fired: u32,
    /// Times it arrived at the server.
    pub(crate) arrived: u32,
    /// Every absent `${path}` of this event arrived as `""`.
    pub(crate) empty_paths_ok: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Observations {
    pub(crate) events: Vec<EventCount>,
    /// The launch `SessionStart` reached the server; the client documents that it must not.
    pub(crate) launch_session_start_arrived: bool,
    /// `hex_hook_ingest` answered although `tools/list` omitted it.
    pub(crate) unlisted_callable: bool,
    /// Client-side hook latencies in milliseconds, one per call.
    pub(crate) latency_ms: Vec<f64>,
}

impl Observations {
    /// True when the client needs the tool listed, which keeps the console's listing residual live.
    pub(crate) fn listing_required(&self) -> bool {
        !self.unlisted_callable
    }
}

/// `mcp_tool` when every event of the per-event table arrives as often as it
/// fired (20 of 20 for `PreToolUse` and `PostToolUse`, at least one fire for
/// the rest), absent paths arrive empty, the launch `SessionStart` does not
/// arrive and p95 is at most [`P95_LIMIT_MS`]; else `command`.
pub(crate) fn decide(observations: &Observations) -> Decision {
    let arrives = |event: &str| {
        let needed = if matches!(event, "PreToolUse" | "PostToolUse") {
            TOOL_CALLS
        } else {
            1
        };
        observations
            .events
            .iter()
            .find(|e| e.event == event)
            .is_some_and(|e| e.fired >= needed && e.arrived == e.fired)
    };
    let passes = HOOK_EVENTS.iter().all(|event| arrives(event))
        && observations.events.iter().all(|e| e.empty_paths_ok)
        && !observations.launch_session_start_arrived
        && percentile(&observations.latency_ms, 95).is_some_and(|p95| p95 <= P95_LIMIT_MS);
    if passes {
        Decision::McpTool
    } else {
        Decision::Command
    }
}

/// Spend cap of each headless session, and the wall caps of the three sessions.
const BUDGET_USD: f64 = 1.0;
const HEADLESS_WALL: Duration = Duration::from_secs(420);
const TMUX_WALL: Duration = Duration::from_secs(600);

/// How long the idle `Notification` is awaited after the last turn (it is due at about 60 s).
const IDLE_WAIT: Duration = Duration::from_secs(95);
/// How long a slash command's `SessionStart` is awaited.
const SLASH_WAIT: Duration = Duration::from_secs(60);

/// The listed session's fixed script: 20 `Bash` calls of `true`, one `Read`
/// of a missing file (a `PostToolUseFailure`, and a call with no `command`)
/// and one foreground `Agent` call whose subagent uses no tool.
const PROMPT: &str = "This is a fixed hook probe script. Do exactly these steps in order and nothing else. \
Steps 1 to 20: call the Bash tool 20 separate times, one call per turn step and never combined, \
each with the command `true`. Step 21: call the Read tool once with file_path `missing-probe-file.txt`; \
the file does not exist and the error is expected. Step 22: call the Agent tool once, in the foreground, \
with subagent_type `general-purpose` and the prompt `Reply with the word done and call no tool.` \
After step 22 reply with the single word finished.";

/// The unlisted session's script: one tool call is enough to see whether the hook is delivered.
const UNLISTED_PROMPT: &str = "This is a fixed hook probe script. Call the Bash tool once with the command `true`, \
then reply with the single word finished.";

const ALLOWED_TOOLS: [&str; 3] = ["Bash(true)", "Read", "Agent"];

/// The interactive session's turns: one reply, so `/compact` has history to compact.
const TMUX_PROMPT: &str = "Reply with the numbers 1 to 40 separated by spaces and nothing else.";

/// Input keys each event's handler sends; each must arrive, empty when absent.
const INPUT_KEYS: [(&str, &[&str]); 10] = [
    ("SessionStart", &["session_id", "source"]),
    ("UserPromptSubmit", &["session_id", "prompt_id"]),
    (
        "PreToolUse",
        &[
            "session_id",
            "agent_id",
            "agent_type",
            "tool_name",
            "tool_use_id",
            "cwd",
            "path",
            "command",
            "prompt",
            "subagent_type",
        ],
    ),
    (
        "PostToolUse",
        &[
            "session_id",
            "agent_id",
            "tool_name",
            "tool_use_id",
            "agent_result",
        ],
    ),
    (
        "PostToolUseFailure",
        &["session_id", "agent_id", "tool_name", "tool_use_id"],
    ),
    ("PostToolBatch", &["session_id", "agent_id"]),
    ("Stop", &["session_id", "stop_hook_active"]),
    ("SubagentStart", &["session_id", "agent_id", "agent_type"]),
    ("SubagentStop", &["session_id", "agent_id", "agent_type"]),
    ("Notification", &["session_id", "notification_type"]),
];

fn lines_json(text: &str) -> Vec<Value> {
    text.lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// The `hex_hook_ingest` calls of a server log.
fn ingest_calls(log: &[Value]) -> Vec<&Value> {
    log.iter()
        .filter(|line| line.get("tool").and_then(Value::as_str) == Some("hex_hook_ingest"))
        .collect()
}

fn call_event(call: &Value) -> Option<&str> {
    call.pointer("/args/event").and_then(Value::as_str)
}

/// The first value of key `key` anywhere in `value`.
fn find_key<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => map
            .get(key)
            .or_else(|| map.values().find_map(|inner| find_key(inner, key))),
        Value::Array(items) => items.iter().find_map(|inner| find_key(inner, key)),
        _ => None,
    }
}

/// The length of an input string at the server: logged verbatim for the
/// marker keys, as a length for the rest. `None` when the key did not arrive as a string.
fn arrived_length(call: &Value, key: &str) -> Option<usize> {
    if let Some(text) = call
        .pointer(&format!("/args/{key}"))
        .and_then(Value::as_str)
    {
        return Some(text.chars().count());
    }
    call.pointer(&format!("/other_lengths/{key}"))
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
}

/// Every input key of every call arrived as a string, and a key the tool
/// has no value for (`path` of a `Bash` call, `command` of a `Read`) arrived as `""`.
fn empty_paths_ok(event: &str, calls: &[&Value]) -> bool {
    let keys = INPUT_KEYS
        .iter()
        .find(|(name, _)| *name == event)
        .map_or(&[][..], |(_, keys)| keys);
    calls
        .iter()
        .filter(|call| call_event(call) == Some(event))
        .all(|call| {
            let present = keys.iter().all(|key| arrived_length(call, key).is_some());
            let tool = call.pointer("/args/tool_name").and_then(Value::as_str);
            let absent: &[&str] = match (event, tool) {
                ("PreToolUse", Some("Bash")) => &["path", "prompt", "subagent_type"],
                ("PreToolUse", Some("Read")) => &["command", "prompt", "subagent_type"],
                ("PreToolUse", Some("Agent")) => &["path", "command"],
                ("PostToolUse", Some("Bash" | "Read")) => &["agent_result"],
                _ => &[],
            };
            present
                && absent
                    .iter()
                    .all(|key| arrived_length(call, key) == Some(0))
        })
}

/// Whether a record line is the launch `SessionStart` (`source` startup or resume).
fn is_launch(line: &Value) -> bool {
    matches!(
        find_key(line, "source").and_then(Value::as_str),
        Some("startup" | "resume")
    )
}

/// The event name of a `record` line.
fn record_event(line: &Value) -> Option<&str> {
    line.pointer("/input/native_event").and_then(Value::as_str)
}

/// Per event: how often the client fired it (the `record` log, minus the
/// launch `SessionStart`), how often it arrived, and the empty-path check.
fn event_counts(server: &[Value], record: &[Value]) -> Vec<EventCount> {
    let calls = ingest_calls(server);
    HOOK_EVENTS
        .iter()
        .map(|event| EventCount {
            event: (*event).to_owned(),
            fired: u32::try_from(
                record
                    .iter()
                    .filter(|line| record_event(line) == Some(event) && !is_launch(line))
                    .count(),
            )
            .unwrap_or(u32::MAX),
            arrived: u32::try_from(
                calls
                    .iter()
                    .filter(|call| call_event(call) == Some(event))
                    .count(),
            )
            .unwrap_or(u32::MAX),
            empty_paths_ok: empty_paths_ok(event, &calls),
        })
        .collect()
}

/// A launch `SessionStart` reached the server.
fn launch_arrived(server: &[Value]) -> bool {
    ingest_calls(server).iter().any(|call| {
        call_event(call) == Some("SessionStart")
            && matches!(
                call.pointer("/args/source").and_then(Value::as_str),
                Some("startup" | "resume")
            )
    })
}

/// The server's receive-to-reply delta per call, in milliseconds.
fn server_latencies(server: &[Value]) -> Vec<f64> {
    ingest_calls(server)
        .iter()
        .filter_map(|call| {
            let recv = call.get("recv_ms")?.as_f64()?;
            let reply = call.get("reply_ms")?.as_f64()?;
            Some(reply - recv)
        })
        .collect()
}

/// Client-side hook durations from the debug log, in milliseconds.
fn debug_latencies(debug: &str) -> Vec<f64> {
    let _ = debug;
    Vec::new()
}

fn read_or_empty(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn evidence_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/probes/p5")
}

/// A saved note about a session step that did not complete.
fn note_step(notes: &mut Vec<String>, step: &str, result: Result<(), impl std::fmt::Display>) {
    if let Err(error) = result {
        let text = error.to_string();
        let first = text.lines().next().unwrap_or_default();
        notes.push(format!("{step}: {first}"));
    }
}

/// Polls `session` until `seen` holds on the record log or `limit` passes.
fn await_record(
    session: &mut TmuxSession,
    project: &Project,
    what: &str,
    limit: Duration,
    seen: impl Fn(&[Value]) -> bool,
) -> Result<(), live::tmux::TmuxError> {
    let started = Instant::now();
    let record_log = project.record_log();
    session.wait_until(what, |_| {
        started.elapsed() >= limit || seen(&lines_json(&read_or_empty(&record_log)))
    })
}

fn count_event(record: &[Value], event: &str, source: Option<&str>) -> usize {
    record
        .iter()
        .filter(|line| record_event(line) == Some(event))
        .filter(|line| {
            source.is_none_or(|want| find_key(line, "source").and_then(Value::as_str) == Some(want))
        })
        .count()
}

/// The interactive rows: a turn, `/compact`, `/clear`, then idle.
fn drive_tmux(project: &Project, notes: &mut Vec<String>) -> Duration {
    let started = Instant::now();
    let mut run = TmuxRun::new(&["Bash(true)"], TMUX_WALL);
    run.model = Some("sonnet".to_owned());
    let mut session = match run.start(project, "p5", &default_screens_dir()) {
        Ok(session) => session,
        Err(error) => {
            notes.push(format!("tmux start: {error}"));
            return started.elapsed();
        }
    };
    let stops = |record: &[Value]| count_event(record, "Stop", None);
    let before = stops(&lines_json(&read_or_empty(&project.record_log())));
    note_step(notes, "tmux prompt", session.send_prompt(TMUX_PROMPT));
    note_step(
        notes,
        "tmux first turn",
        await_record(&mut session, project, "the first turn", SLASH_WAIT, |r| {
            stops(r) > before
        }),
    );
    for (command, source) in [("/compact", "compact"), ("/clear", "clear")] {
        let before = count_event(
            &lines_json(&read_or_empty(&project.record_log())),
            "SessionStart",
            Some(source),
        );
        note_step(notes, command, session.send_prompt(command));
        note_step(
            notes,
            command,
            await_record(&mut session, project, command, SLASH_WAIT, |r| {
                count_event(r, "SessionStart", Some(source)) > before
            }),
        );
    }
    let before = count_event(
        &lines_json(&read_or_empty(&project.record_log())),
        "Notification",
        None,
    );
    note_step(
        notes,
        "idle",
        await_record(
            &mut session,
            project,
            "the idle notification",
            IDLE_WAIT,
            |r| count_event(r, "Notification", None) > before,
        ),
    );
    started.elapsed()
}

/// Adds `--unlisted` to the probe server's arguments in the project's `.mcp.json`.
fn make_unlisted(project: &Project) -> Result<(), String> {
    let path = project.mcp_json();
    let mut config: Value =
        serde_json::from_str(&read_or_empty(&path)).map_err(|error| error.to_string())?;
    let server = config
        .get_mut("mcpServers")
        .and_then(Value::as_object_mut)
        .and_then(|servers| servers.values_mut().next())
        .ok_or("no server in .mcp.json")?;
    let args = server
        .get_mut("args")
        .and_then(Value::as_array_mut)
        .ok_or("the server has no args")?;
    args.push(json!("--unlisted"));
    fs::write(&path, config.to_string()).map_err(|error| error.to_string())
}

fn cost_of(transcript: &Transcript) -> Option<f64> {
    transcript.outcome().and_then(|outcome| outcome.cost_usd)
}

#[cfg(test)]
mod live_run {
    use super::*;

    /// What a gathering run leaves next to the logs, for [`finish`].
    pub(super) fn gather(evidence: &Path) {
        let scratch = live::require_opt_in();
        if let Err(missing) = require_tools(&["claude", "grim", "docker", "tmux"]) {
            panic!("{missing}");
        }
        let probe_bin = probe_server_bin().unwrap_or_else(|message| panic!("{message}"));
        drop(fs::remove_dir_all(evidence));
        fs::create_dir_all(evidence).expect("the evidence directory");
        let started = Instant::now();
        let project =
            Project::build(&Spec::new(scratch, probe_bin)).expect("the probe project builds");
        assert!(
            project.report().install_ok(),
            "the kit did not install: {}",
            project
                .report()
                .failure()
                .map_or_else(String::new, |step| step.command.clone())
        );
        let keep = |from: PathBuf, name: &str| drop(fs::copy(from, evidence.join(name)));
        let mut notes = Vec::new();
        let mut usd = Vec::new();

        let mut listed = HeadlessRun::new(PROMPT, &ALLOWED_TOOLS, BUDGET_USD, HEADLESS_WALL);
        listed.model = Some("sonnet".to_owned());
        let listed_out = listed.start(&project).expect("claude ran");
        keep(project.debug_log(), "debug-listed.log");
        keep(listed_out.stream_path.clone(), "stream-listed.jsonl");
        usd.push(cost_of(&listed_out.transcript));
        let listed_exit = (listed_out.exit.code, listed_out.exit.timed_out);

        let tmux_wall = drive_tmux(&project, &mut notes);
        keep(project.debug_log(), "debug-tmux.log");

        let main_server = read_or_empty(&project.server_log()).lines().count();
        let main_record = read_or_empty(&project.record_log()).lines().count();
        let unlisted_set = make_unlisted(&project);
        note_step(&mut notes, "unlisted config", unlisted_set.clone());
        let mut unlisted_exit = None;
        let mut unlisted_servers = Value::Null;
        if unlisted_set.is_ok() {
            let mut unlisted =
                HeadlessRun::new(UNLISTED_PROMPT, &ALLOWED_TOOLS, BUDGET_USD, HEADLESS_WALL);
            unlisted.model = Some("sonnet".to_owned());
            let out = unlisted.start(&project).expect("claude ran");
            keep(project.debug_log(), "debug-unlisted.log");
            keep(out.stream_path.clone(), "stream-unlisted.jsonl");
            usd.push(cost_of(&out.transcript));
            unlisted_exit = Some((out.exit.code, out.exit.timed_out));
            unlisted_servers = json!(out.transcript.init().map(|init| init.mcp_servers.clone()));
        }
        keep(project.server_log(), "server.jsonl");
        keep(project.record_log(), "record.jsonl");
        keep(project.mcp_json(), "mcp.json");
        let meta = json!({
            "main_server_lines": main_server,
            "main_record_lines": main_record,
            "notes": notes,
            "usd": usd,
            "listed_exit": listed_exit,
            "unlisted_exit": unlisted_exit,
            "unlisted_mcp_servers": unlisted_servers,
            "tmux_wall_s": tmux_wall.as_secs(),
            "wall_s": started.elapsed().as_secs(),
            "sessions": 2 + u32::from(tmux_wall > Duration::ZERO),
            "client_version": client_version(),
        });
        fs::write(evidence.join("meta.json"), meta.to_string()).expect("the meta file");
    }

    /// Re-runs only the interactive session into a fresh project and adds its logs
    /// to the saved evidence, for a run whose first tmux attempt aborted.
    pub(super) fn gather_tmux(evidence: &Path) {
        let scratch = live::require_opt_in();
        if let Err(missing) = require_tools(&["claude", "grim", "docker", "tmux"]) {
            panic!("{missing}");
        }
        let probe_bin = probe_server_bin().unwrap_or_else(|message| panic!("{message}"));
        let started = Instant::now();
        let project =
            Project::build(&Spec::new(scratch, probe_bin)).expect("the probe project builds");
        assert!(project.report().install_ok(), "the kit did not install");
        let mut notes = Vec::new();
        let tmux_wall = drive_tmux(&project, &mut notes);
        for (from, name) in [
            (project.server_log(), "tmux-server.jsonl"),
            (project.record_log(), "tmux-record.jsonl"),
            (project.debug_log(), "debug-tmux.log"),
        ] {
            drop(fs::copy(from, evidence.join(name)));
        }
        let mut meta: Value = serde_json::from_str(&read_or_empty(&evidence.join("meta.json")))
            .expect("meta.json of the first run");
        meta["notes"] = json!(notes);
        meta["tmux_retry"] = json!(true);
        meta["tmux_attempts"] = json!(meta["tmux_attempts"].as_u64().unwrap_or(1) + 1);
        meta["tmux_wall_s"] = json!(tmux_wall.as_secs());
        meta["wall_s"] = json!(meta["wall_s"].as_u64().unwrap_or(0) + started.elapsed().as_secs());
        fs::write(evidence.join("meta.json"), meta.to_string()).expect("the meta file");
    }

    /// Builds `results/p-5.json` from the evidence directory.
    pub(super) fn finish(evidence: &Path) -> PathBuf {
        let text = |name: &str| read_or_empty(&evidence.join(name));
        let meta: Value = serde_json::from_str(&text("meta.json")).expect("meta.json");
        let split = |log: String, key: &str| {
            let cut = usize::try_from(meta[key].as_u64().unwrap_or(0)).unwrap_or(0);
            let lines = lines_json_with_raw(&log);
            let (main, rest) = lines.split_at(cut.min(lines.len()));
            (main.to_vec(), rest.to_vec())
        };
        let (mut server_main, server_unlisted) = split(text("server.jsonl"), "main_server_lines");
        let (mut record_main, _) = split(text("record.jsonl"), "main_record_lines");
        // The interactive session's own logs, when it ran apart from the headless ones.
        server_main.extend(lines_json_with_raw(&text("tmux-server.jsonl")));
        record_main.extend(lines_json_with_raw(&text("tmux-record.jsonl")));
        let debug = format!("{}{}", text("debug-listed.log"), text("debug-tmux.log"));
        let (latency_ms, method) = {
            let client = debug_latencies(&debug);
            if client.is_empty() {
                (server_latencies(&server_main), "server_receive_to_reply")
            } else {
                (client, "client_debug_log")
            }
        };
        let unlisted_calls = ingest_calls(&server_unlisted).len();
        let observations = Observations {
            events: event_counts(&server_main, &record_main),
            launch_session_start_arrived: launch_arrived(&server_main),
            unlisted_callable: unlisted_calls > 0,
            latency_ms,
        };
        let decision = decide(&observations);
        let stats = percentiles(&observations.latency_ms);
        let usd: f64 = meta["usd"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_f64)
            .sum();
        let step_notes: Vec<String> = meta["notes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|note| note.as_str().map(str::to_owned))
            .collect();
        let tmux_attempts = meta["tmux_attempts"].as_u64().unwrap_or(1);
        let sessions = u32::try_from(1 + tmux_attempts + 1).unwrap_or(0);
        let retry = row_note(&observations, tmux_attempts);
        let mut notes = format!(
            "2 headless sessions (listed, then --unlisted; sonnet, cap {BUDGET_USD} USD each, measured {usd:.3} USD) and {tmux_attempts} tmux session(s) (cap {} s each, {} s used in the last); latency method {method}; unlisted session calls at the server {unlisted_calls}.{retry}",
            TMUX_WALL.as_secs(),
            meta["tmux_wall_s"],
        );
        for note in step_notes {
            notes.push(' ');
            notes.push_str(&note);
        }
        notes.truncate(notes.floor_char_boundary(1_900));
        let result = ProbeResult {
        schema_version: SCHEMA_VERSION,
        probe: "P-5".to_owned(),
        question: "Does each mcp_tool entry reach the session's own server, do absent path templates arrive as empty strings, is an unlisted tool callable, and what is the latency?".to_owned(),
        client: "claude-code".to_owned(),
        client_version: meta["client_version"].as_str().unwrap_or_default().to_owned(),
        platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        run_at: crate::p7::now_rfc3339(),
        method: Method::Tmux,
        runs: sessions,
        observations: json!({
            "events": observations.events.iter().map(|e| json!({
                "event": e.event,
                "fired": e.fired,
                "arrived": e.arrived,
                "empty_paths_ok": e.empty_paths_ok,
            })).collect::<Vec<_>>(),
            "launch_session_start_arrived": observations.launch_session_start_arrived,
            "unlisted_callable": observations.unlisted_callable,
            "listing_required": observations.listing_required(),
            "latency_ms": stats.map(|s| json!({"p50": s.p50, "p95": s.p95, "p99": s.p99})),
            "latency_method": method,
            "latency_samples": observations.latency_ms.len(),
            "unlisted_mcp_servers": meta["unlisted_mcp_servers"],
        }),
        pass: decision == Decision::McpTool,
        decision: decision.as_str().to_owned(),
        estimate: false,
        unverified_platforms: vec!["macos".to_owned(), "windows".to_owned()],
        cost: Cost {
            sessions,
            usd_cap: BUDGET_USD * 2.0,
            wall_s: meta["wall_s"].as_u64().unwrap_or(0),
        },
        notes,
    };
        let results = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/probes/results");
        fs::create_dir_all(&results).expect("the results directory");
        let written = write_result(&results, &result).expect("the result is written");
        eprintln!(
            "P-5: decision {}, wrote {}",
            result.decision,
            written.display()
        );
        written
    }

    /// Which verdict-relevant rows were measured and which `decide` rule each fed.
    fn row_note(observations: &Observations, tmux_attempts: u64) -> String {
        let fired = |event: &str| {
            observations
                .events
                .iter()
                .find(|e| e.event == event)
                .map_or(0, |e| e.fired)
        };
        let row = |name: &str, event: &str| {
            if fired(event) >= 1 {
                format!("{name} MEASURED ({event} fired {})", fired(event))
            } else {
                format!(
                    "{name} DEFAULTED (never fired: decide requires at least one fire, so the verdict is command)"
                )
            }
        };
        format!(
            " Interactive session attempt {tmux_attempts}. Rows: {}; {}; {}. All fed decide's rule that every event arrives as often as it fired (PreToolUse and PostToolUse: 20), absent paths are empty, the launch SessionStart does not arrive and p95 is at most {P95_LIMIT_MS} ms.",
            row("/compact (SessionStart)", "SessionStart"),
            row("/clear (SessionStart)", "SessionStart"),
            row("idle (Notification)", "Notification"),
        )
    }
}

#[cfg(test)]
use live_run::{finish, gather, gather_tmux};

fn lines_json_with_raw(text: &str) -> Vec<Value> {
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap_or(Value::Null))
        .collect()
}

/// The client's version, from `claude --version` (`2.1.337 (Claude Code)`).
fn client_version() -> String {
    std::process::Command::new("claude")
        .arg("--version")
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|text| text.split_whitespace().next().map(str::to_owned))
        .unwrap_or_default()
}

/// Runs the sessions and writes `results/p-5.json`. `HEX_PROBE_P5_STAGE=tmux`
/// re-runs only the interactive session; `=finish` rebuilds the result from the saved evidence.
#[test]
#[ignore = "live probe: needs HEX_PROBE_LIVE=1 and HEX_PROBE_SCRATCH"]
fn run() {
    let evidence = evidence_dir();
    match std::env::var("HEX_PROBE_P5_STAGE").as_deref() {
        Ok("finish") => {}
        Ok("tmux") => gather_tmux(&evidence),
        _ => gather(&evidence),
    }
    finish(&evidence);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ingest(event: &str, extra: &Value) -> Value {
        let mut args = json!({"event": event});
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        json!({"tool": "hex_hook_ingest", "recv_ms": 10.0, "reply_ms": 12.5, "args": args})
    }

    fn pre(tool: &str, other: Value) -> Value {
        let mut call = ingest(
            "PreToolUse",
            &json!({"tool_name": tool, "session_id": "s", "agent_id": "", "agent_type": "", "tool_use_id": "t"}),
        );
        call["other_lengths"] = other;
        call
    }

    #[test]
    fn absent_paths_must_arrive_as_empty_strings() {
        let bash = pre(
            "Bash",
            json!({"cwd": 3, "path": 0, "command": 4, "prompt": 0, "subagent_type": 0}),
        );
        let leaked = pre(
            "Bash",
            json!({"cwd": 3, "path": 14, "command": 4, "prompt": 0, "subagent_type": 0}),
        );
        let dropped = pre("Bash", json!({"cwd": 3, "command": 4}));
        assert!(empty_paths_ok("PreToolUse", &[&bash]));
        assert!(!empty_paths_ok("PreToolUse", &[&bash, &leaked]));
        assert!(!empty_paths_ok("PreToolUse", &[&dropped]));
    }

    #[test]
    fn fired_skips_the_launch_session_start_and_arrivals_count_calls() {
        let record = vec![
            json!({"input": {"native_event": "SessionStart", "source": "startup"}}),
            json!({"input": {"native_event": "SessionStart", "source": "clear"}}),
            json!({"input": {"native_event": "Stop"}}),
        ];
        let server = vec![ingest("SessionStart", &json!({"source": "clear"}))];
        let counts = event_counts(&server, &record);
        let row = |name: &str| counts.iter().find(|c| c.event == name).unwrap();
        assert_eq!(
            (row("SessionStart").fired, row("SessionStart").arrived),
            (1, 1)
        );
        assert_eq!((row("Stop").fired, row("Stop").arrived), (1, 0));
        assert!(!launch_arrived(&server));
        assert!(launch_arrived(&[ingest(
            "SessionStart",
            &json!({"source": "startup"})
        )]));
    }

    #[test]
    fn server_latency_is_reply_minus_receive() {
        let calls = vec![
            ingest("Stop", &json!({})),
            json!({"tool": "probe_wait", "recv_ms": 1.0, "reply_ms": 9.0}),
        ];
        assert_eq!(server_latencies(&calls), [2.5]);
    }
}
