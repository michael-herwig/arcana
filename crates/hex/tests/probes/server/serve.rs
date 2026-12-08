//! `serve --log <file> [--unlisted] [--channel] [--script <file>]`: an MCP
//! server over stdio, newline-delimited JSON-RPC 2.0.
//!
//! Tools: `hex_hook_ingest` (hidden from `tools/list` with `--unlisted`, still
//! answered) and `probe_wait {timeout_s}`. The spool is `$HEX_PROBE_SPOOL`, or
//! `spool/` beside the log. `probe_wait` returns early with the marker of a
//! spool file; `--channel` pushes each spool file as a
//! `notifications/claude/channel`. The script is a JSON object keyed by event
//! name: `{"additionalContext": <marker>}`, `{"block": <reason>}` or null.

use std::fs::{self, OpenOptions};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use super::spool::{lock, take_marker, tick, unix_ms};

/// Keys whose values are markers or ids; the log keeps these verbatim.
const LOGGED: &[&str] = &[
    "v",
    "event",
    "session_id",
    "prompt_id",
    "agent_id",
    "agent_type",
    "tool_use_id",
    "agent_result",
    "tool_name",
    "source",
    "notification_type",
    "stop_hook_active",
    "marker",
    "id",
    "timeout_s",
];
const DEFAULT_PROTOCOL: &str = "2025-06-18";
const MAX_WAIT_S: f64 = 3_600.0;

type Out = Arc<Mutex<dyn Write + Send>>;

pub(crate) struct Options {
    log: PathBuf,
    spool: PathBuf,
    unlisted: bool,
    channel: bool,
    script: Map<String, Value>,
}

impl Options {
    /// The hook output object for `event`: context, a block, or nothing (`{}`).
    fn reply(&self, event: &str) -> Value {
        let entry = self.script.get(event);
        if let Some(marker) = entry
            .and_then(|e| e.get("additionalContext"))
            .and_then(Value::as_str)
        {
            json!({"hookSpecificOutput": {"hookEventName": event, "additionalContext": marker}})
        } else if let Some(reason) = entry.and_then(|e| e.get("block")).and_then(Value::as_str) {
            json!({"decision": "block", "reason": reason})
        } else {
            json!({})
        }
    }

    fn tools(&self) -> Value {
        let ingest = json!({
            "name": "hex_hook_ingest",
            "description": "Probe stand-in for the hex hook ingest tool.",
            "inputSchema": {"type": "object", "additionalProperties": true}
        });
        let wait = json!({
            "name": "probe_wait",
            "description": "Waits until a spool file appears or timeout_s passes.",
            "inputSchema": {
                "type": "object",
                "properties": {"timeout_s": {"type": "number"}},
                "required": ["timeout_s"]
            }
        });
        if self.unlisted {
            json!([wait])
        } else {
            json!([ingest, wait])
        }
    }

    fn log_call(&self, tool: &str, args: &Value, recv_ms: f64, reply_ms: f64, recv_unix_ms: u64) {
        let mut kept = Map::new();
        let mut lengths = Map::new();
        for (key, value) in args.as_object().into_iter().flatten() {
            if LOGGED.contains(&key.as_str()) {
                kept.insert(key.clone(), value.clone());
            } else if let Some(text) = value.as_str() {
                // Only the length: it tells an empty `${path}` from a filled one.
                lengths.insert(key.clone(), json!(text.chars().count()));
            }
        }
        let step = args
            .get("prompt")
            .and_then(Value::as_str)
            .and_then(|prompt| {
                prompt
                    .lines()
                    .find_map(|line| line.strip_prefix("Hex-Step: "))
            });
        let mut line = json!({
            "tool": tool, "recv_ms": recv_ms, "reply_ms": reply_ms,
            "recv_unix_ms": recv_unix_ms, "args": kept, "other_lengths": lengths,
            "hex_step": step,
        })
        .to_string();
        line.push('\n');
        let written = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log)
            .and_then(|mut file| file.write_all(line.as_bytes()));
        if let Err(error) = written {
            eprintln!("probe-server serve: log write failed: {error}");
        }
    }
}

fn send(out: &Out, message: &Value) {
    let mut line = message.to_string();
    line.push('\n');
    let mut sink = lock(out);
    if let Err(error) = sink.write_all(line.as_bytes()).and_then(|()| sink.flush()) {
        eprintln!("probe-server serve: stdout write failed: {error}");
    }
}

fn text_result(text: &str, structured: Option<&Value>) -> Value {
    let mut result = json!({"content": [{"type": "text", "text": text}]});
    if let (Some(structured), Some(map)) = (structured, result.as_object_mut()) {
        map.insert("structuredContent".to_owned(), structured.clone());
    }
    result
}

/// Runs one `tools/call` and returns its result; blocks for `probe_wait`.
fn call(options: &Options, name: &str, args: &Value, stop: &AtomicBool) -> Value {
    match name {
        "hex_hook_ingest" => {
            let event = args
                .get("event")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let answer = options.reply(event);
            text_result(&answer.to_string(), Some(&answer))
        }
        "probe_wait" => {
            let secs = args
                .get("timeout_s")
                .and_then(Value::as_f64)
                .filter(|secs| secs.is_finite())
                .unwrap_or(0.0)
                .clamp(0.0, MAX_WAIT_S);
            let deadline = Instant::now() + Duration::from_secs_f64(secs);
            loop {
                if let Some(marker) = take_marker(&options.spool) {
                    return text_result(&format!("marker={marker}"), None);
                }
                if Instant::now() >= deadline || stop.load(Ordering::Relaxed) {
                    return text_result("timeout", None);
                }
                tick();
            }
        }
        other => {
            let mut result = text_result(&format!("unknown tool {other}"), None);
            if let Some(map) = result.as_object_mut() {
                map.insert("isError".to_owned(), json!(true));
            }
            result
        }
    }
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// Serves requests from `input` until it ends; `out` carries JSON-RPC frames only.
pub(crate) fn serve(input: impl BufRead, out: &Out, options: &Options) {
    let started = Instant::now();
    let stop = AtomicBool::new(false);
    let ms = |at: Instant| at.duration_since(started).as_secs_f64() * 1_000.0;
    std::thread::scope(|scope| {
        if options.channel {
            // Drains the spool once more after `stop`, so no file is left behind at EOF.
            scope.spawn(|| {
                loop {
                    match take_marker(&options.spool) {
                        Some(marker) => send(
                            out,
                            &json!({
                                "jsonrpc": "2.0",
                                "method": "notifications/claude/channel",
                                "params": {"content": marker}
                            }),
                        ),
                        None if stop.load(Ordering::Relaxed) => break,
                        None => tick(),
                    }
                }
            });
        }
        for line in input.lines().map_while(Result::ok) {
            let Ok(request) = serde_json::from_str::<Value>(&line) else {
                eprintln!("probe-server serve: skipped a line that is not JSON");
                continue;
            };
            let Some(id) = request.get("id").cloned() else {
                continue; // a notification needs no reply
            };
            let params = request.get("params").cloned().unwrap_or(Value::Null);
            match request.get("method").and_then(Value::as_str) {
                Some("initialize") => {
                    let protocol = params
                        .get("protocolVersion")
                        .and_then(Value::as_str)
                        .unwrap_or(DEFAULT_PROTOCOL);
                    let capabilities = if options.channel {
                        json!({"tools": {}, "experimental": {"claude/channel": {}}})
                    } else {
                        json!({"tools": {}})
                    };
                    send(
                        out,
                        &json!({"jsonrpc": "2.0", "id": id, "result": {
                            "protocolVersion": protocol,
                            "capabilities": capabilities,
                            "serverInfo": {"name": "probe-server", "version": "0.0.0"}
                        }}),
                    );
                }
                Some("ping") => send(out, &json!({"jsonrpc": "2.0", "id": id, "result": {}})),
                Some("tools/list") => {
                    send(
                        out,
                        &json!({"jsonrpc": "2.0", "id": id, "result": {"tools": options.tools()}}),
                    );
                }
                Some("tools/call") => {
                    let name = params
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    let args = params.get("arguments").cloned().unwrap_or(Value::Null);
                    let (recv, recv_unix) = (Instant::now(), unix_ms());
                    // Each call runs on its own thread so a long wait never blocks the next request.
                    let stop = &stop;
                    scope.spawn(move || {
                        let result = call(options, &name, &args, stop);
                        send(out, &json!({"jsonrpc": "2.0", "id": id, "result": result}));
                        options.log_call(&name, &args, ms(recv), ms(Instant::now()), recv_unix);
                    });
                }
                _ => send(out, &error(&id, -32601, "method not found")),
            }
        }
        stop.store(true, Ordering::Relaxed);
    });
}

fn load_script(path: &str) -> Result<Map<String, Value>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("cannot read --script {path}: {e}"))?;
    match serde_json::from_str(&text) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) | Err(_) => Err(format!(
            "--script {path} must hold a JSON object keyed by event name"
        )),
    }
}

pub(crate) fn run(args: &[String]) -> ExitCode {
    let Some(log) = super::flag(args, "--log") else {
        return super::usage(
            "serve needs --log <file>",
            "run `probe-server serve --log <file> [--unlisted] [--channel] [--script <file>]`",
        );
    };
    let script = match super::flag(args, "--script").map(load_script).transpose() {
        Ok(script) => script.unwrap_or_default(),
        Err(message) => return super::usage(&message, "pass a readable JSON script"),
    };
    let log = PathBuf::from(log);
    let spool = std::env::var_os("HEX_PROBE_SPOOL").map_or_else(
        || log.parent().unwrap_or(Path::new(".")).join("spool"),
        PathBuf::from,
    );
    let options = Options {
        log,
        spool,
        unlisted: args.iter().any(|arg| arg == "--unlisted"),
        channel: args.iter().any(|arg| arg == "--channel"),
        script,
    };
    let out: Out = Arc::new(Mutex::new(std::io::stdout()));
    serve(std::io::stdin().lock(), &out, &options);
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(dir: &Path, unlisted: bool, channel: bool) -> Options {
        let script = json!({
            "SessionStart": {"additionalContext": "CTX-1"},
            "Stop": {"block": "frame-here"},
            "PreToolUse": null
        });
        Options {
            log: dir.join("calls.jsonl"),
            spool: dir.join("spool"),
            unlisted,
            channel,
            script: script.as_object().unwrap().clone(),
        }
    }

    /// Feeds `requests` through a pipe and returns every frame the server wrote.
    fn converse(options: &Options, requests: &[Value]) -> Vec<Value> {
        let (reader, mut writer) = std::io::pipe().unwrap();
        for request in requests {
            writeln!(writer, "{request}").unwrap();
        }
        drop(writer);
        let sink = Arc::new(Mutex::new(Vec::<u8>::new()));
        let out: Out = sink.clone();
        serve(std::io::BufReader::new(reader), &out, options);
        let bytes = lock(&sink).clone();
        let text = String::from_utf8(bytes).unwrap();
        // Stdout holds only JSON-RPC frames, one per line.
        text.lines()
            .map(|line| {
                let frame: Value = serde_json::from_str(line).unwrap();
                assert_eq!(frame["jsonrpc"], "2.0", "{line}");
                frame
            })
            .collect()
    }

    fn by_id(frames: &[Value], id: u64) -> &Value {
        frames.iter().find(|f| f["id"] == id).unwrap()
    }

    fn rpc(id: u64, method: &str, params: &Value) -> Value {
        json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
    }

    fn call_request(id: u64, name: &str, arguments: &Value) -> Value {
        rpc(
            id,
            "tools/call",
            &json!({"name": name, "arguments": arguments}),
        )
    }

    fn tool_names(frame: &Value) -> Vec<&str> {
        frame["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect()
    }

    #[test]
    fn speaks_initialize_list_and_call_with_only_json_rpc_on_stdout() {
        let dir = tempfile::tempdir().unwrap();
        let frames = converse(
            &options(dir.path(), false, false),
            &[
                rpc(1, "initialize", &json!({"protocolVersion": "2099-01-01"})),
                json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
                rpc(2, "tools/list", &json!({})),
                call_request(
                    3,
                    "hex_hook_ingest",
                    &json!({"event": "SessionStart", "session_id": "s1", "cwd": "/x", "path": ""}),
                ),
                call_request(4, "hex_hook_ingest", &json!({"event": "Stop"})),
                call_request(5, "hex_hook_ingest", &json!({"event": "PreToolUse"})),
                rpc(6, "nope", &json!({})),
            ],
        );
        assert_eq!(frames.len(), 6, "the notification gets no reply");
        let init = by_id(&frames, 1);
        assert_eq!(init["result"]["protocolVersion"], "2099-01-01");
        assert!(init["result"]["capabilities"]["experimental"].is_null());
        assert_eq!(
            tool_names(by_id(&frames, 2)),
            ["hex_hook_ingest", "probe_wait"]
        );
        assert_eq!(
            by_id(&frames, 3)["result"]["structuredContent"]["hookSpecificOutput"]["additionalContext"],
            "CTX-1"
        );
        assert_eq!(
            by_id(&frames, 4)["result"]["structuredContent"]["decision"],
            "block"
        );
        assert_eq!(by_id(&frames, 5)["result"]["structuredContent"], json!({}));
        assert_eq!(by_id(&frames, 6)["error"]["code"], -32601);
    }

    #[test]
    fn unlisted_hides_the_ingest_tool_but_still_answers_it() {
        let dir = tempfile::tempdir().unwrap();
        let frames = converse(
            &options(dir.path(), true, false),
            &[
                rpc(1, "tools/list", &json!({})),
                call_request(2, "hex_hook_ingest", &json!({"event": "SessionStart"})),
            ],
        );
        assert_eq!(tool_names(by_id(&frames, 1)), ["probe_wait"]);
        assert_eq!(
            by_id(&frames, 2)["result"]["structuredContent"]["hookSpecificOutput"]["additionalContext"],
            "CTX-1"
        );
    }

    #[test]
    fn logs_each_call_with_times_and_markers_but_only_lengths_of_other_text() {
        let dir = tempfile::tempdir().unwrap();
        converse(
            &options(dir.path(), false, false),
            &[call_request(
                1,
                "hex_hook_ingest",
                &json!({"event": "PreToolUse", "tool_use_id": "tu1", "path": "", "command": "secret text", "prompt": "a\nHex-Step: Q2.1\n"}),
            )],
        );
        let text = fs::read_to_string(dir.path().join("calls.jsonl")).unwrap();
        let entry: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
        assert_eq!(entry["tool"], "hex_hook_ingest");
        assert_eq!(entry["args"]["tool_use_id"], "tu1");
        assert_eq!(entry["other_lengths"]["path"], 0);
        assert_eq!(entry["other_lengths"]["command"], 11);
        assert_eq!(entry["hex_step"], "Q2.1");
        assert!(entry["reply_ms"].as_f64().unwrap() >= entry["recv_ms"].as_f64().unwrap());
        assert!(!text.contains("secret text"));
    }

    #[test]
    fn probe_wait_times_out_or_returns_a_spool_marker() {
        let dir = tempfile::tempdir().unwrap();
        let opts = options(dir.path(), false, false);
        fs::create_dir_all(&opts.spool).unwrap();
        let quiet = converse(
            &opts,
            &[call_request(1, "probe_wait", &json!({"timeout_s": 0}))],
        );
        assert_eq!(by_id(&quiet, 1)["result"]["content"][0]["text"], "timeout");
        fs::write(opts.spool.join("m1"), "WAKE-9").unwrap();
        let woken = converse(
            &opts,
            &[call_request(2, "probe_wait", &json!({"timeout_s": 30}))],
        );
        assert_eq!(
            by_id(&woken, 2)["result"]["content"][0]["text"],
            "marker=WAKE-9"
        );
    }

    #[test]
    fn channel_declares_the_capability_and_pushes_one_notification_per_spool_file() {
        let dir = tempfile::tempdir().unwrap();
        let opts = options(dir.path(), false, true);
        fs::create_dir_all(&opts.spool).unwrap();
        fs::write(opts.spool.join("a"), "PUSH-1").unwrap();
        fs::write(opts.spool.join("b"), "PUSH-2").unwrap();
        let frames = converse(&opts, &[rpc(1, "initialize", &json!({}))]);
        assert_eq!(
            by_id(&frames, 1)["result"]["capabilities"]["experimental"]["claude/channel"],
            json!({})
        );
        let pushed: Vec<&str> = frames
            .iter()
            .filter(|f| f["method"] == "notifications/claude/channel")
            .map(|f| f["params"]["content"].as_str().unwrap())
            .collect();
        assert_eq!(pushed, ["PUSH-1", "PUSH-2"]);
    }
}
