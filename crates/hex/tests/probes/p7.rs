//! P-7: does grim render a native `mcp_tool` handler, the `claude.event`
//! overrides and an `asyncRewake` entry, and does each entry fire?

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::live;
use super::live::headless::{Event, HeadlessRun, Transcript};
use super::live::project::{Project, Spec, Step, probe_server_bin, require_tools};
use super::result::{
    Cost, HOOK_EVENTS, Method, ProbeResult, SCHEMA_VERSION, Transport, write_result,
};

pub(crate) type Decision = Transport;

/// The events a headless session can trigger; each must render and fire.
pub(crate) const MUST_FIRE: [&str; 9] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PostToolBatch",
    "SubagentStart",
    "SubagentStop",
    "Stop",
];

/// One hook entry grim rendered for the probe hook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    /// An event of the console's per-event table, or a variant such as `SessionStart:clear`.
    pub(crate) event: String,
    /// Rendered as a Claude hook of `type: "mcp_tool"`.
    pub(crate) rendered: bool,
    /// Seen at least once in the server log or the `record` log.
    pub(crate) fired: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Observations {
    /// `grim build` passed for the schema 2 hook and the MCP descriptor.
    pub(crate) build_ok: bool,
    /// `grim install` succeeded.
    pub(crate) install_ok: bool,
    /// One entry per event of the hook table, plus any variant entries.
    pub(crate) entries: Vec<Entry>,
    /// One `asyncRewake` command entry rendered on `Stop`.
    pub(crate) async_rewake_rendered: bool,
}

/// `mcp_tool` when the build and install pass, every event of the hook table renders as
/// `mcp_tool`, the `asyncRewake` entry renders, and every [`MUST_FIRE`]
/// event fired; else `command`.
pub(crate) fn decide(observations: &Observations) -> Decision {
    let entry = |event: &str| observations.entries.iter().find(|e| e.event == event);
    let every_event_renders = HOOK_EVENTS
        .iter()
        .all(|event| entry(event).is_some_and(|e| e.rendered));
    let variants_render = observations.entries.iter().all(|e| e.rendered);
    let triggerable_fire = MUST_FIRE
        .iter()
        .all(|event| entry(event).is_some_and(|e| e.fired));
    let passes = observations.build_ok
        && observations.install_ok
        && observations.async_rewake_rendered
        && every_event_renders
        && variants_render
        && triggerable_fire;
    if passes {
        Decision::McpTool
    } else {
        Decision::Command
    }
}

#[path = "server/spool.rs"]
#[expect(
    dead_code,
    reason = "only the timestamp formatter of the probe server's clocks is used"
)]
mod clock;

/// The current time as an RFC 3339 UTC timestamp, for `run_at`.
pub(crate) fn now_rfc3339() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    clock::rfc3339(i64::try_from(secs).unwrap_or(0))
}

/// The MCP server key the kit's handlers name; grim's own key is read from `.mcp.json`.
const HANDLER_SERVER: &str = "hex-probe-mcp";

/// Spend and time caps of the one headless session.
const BUDGET_USD: f64 = 1.0;
const WALL_CAP: Duration = Duration::from_secs(300);

/// The fixed script of the session: one `Bash` call, one `Read` of a missing
/// file, one foreground `Agent` call whose subagent runs `Bash true`.
const PROMPT: &str = "This is a fixed hook probe script. Do exactly these three steps in order \
and nothing else. Step 1: call the Bash tool once with the command `echo hex-probe-one`. \
Step 2: call the Read tool once with file_path `missing-probe-file.txt`; the file does not exist \
and the error is expected. Step 3: call the Agent tool once, in the foreground, with \
subagent_type `general-purpose` and the prompt `Call the Bash tool once with the command true, \
then reply done.` After step 3 reply with the single word finished.";

const ALLOWED_TOOLS: [&str; 4] = ["Bash(echo *)", "Bash(true)", "Read", "Agent"];

/// What a rendered `.claude/settings.local.json` holds for the probe hook.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Rendered {
    /// `(event, matcher)` of every `type: "mcp_tool"` handler.
    pub(crate) mcp_tool: Vec<(String, Option<String>)>,
    /// A command handler on `Stop` carries `asyncRewake: true`.
    pub(crate) async_rewake_on_stop: bool,
}

pub(crate) fn rendered(settings: &Value) -> Rendered {
    let mut out = Rendered::default();
    let events = settings.get("hooks").and_then(Value::as_object);
    for (event, groups) in events.into_iter().flatten() {
        for group in groups.as_array().into_iter().flatten() {
            let matcher = group
                .get("matcher")
                .and_then(Value::as_str)
                .map(str::to_owned);
            for handler in group
                .get("hooks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                match handler.get("type").and_then(Value::as_str) {
                    Some("mcp_tool") => out.mcp_tool.push((event.clone(), matcher.clone())),
                    Some("command")
                        if event == "Stop"
                            && handler.get("asyncRewake") == Some(&Value::Bool(true)) =>
                    {
                        out.async_rewake_on_stop = true;
                    }
                    _ => {}
                }
            }
        }
    }
    out
}

/// The events seen in the server log (`args.event`) and in the `record` log
/// (`input.native_event`, the client's own name for the event).
pub(crate) fn logged_events(
    server_log: &str,
    record_log: &str,
) -> (BTreeSet<String>, BTreeSet<String>) {
    let events = |log: &str, pointer: &str| -> BTreeSet<String> {
        log.lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter_map(|line| {
                line.pointer(pointer)
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .collect()
    };
    (
        events(server_log, "/args/event"),
        events(record_log, "/input/native_event"),
    )
}

/// One row per event of the hook table plus the `SessionStart` variants.
///
/// `SessionStart` renders through its `clear` and `compact` entries and fires
/// through the `record` entry, which the launch event reaches.
pub(crate) fn entries(
    rendered: &Rendered,
    server: &BTreeSet<String>,
    record: &BTreeSet<String>,
) -> Vec<Entry> {
    let renders = |event: &str, matcher: Option<&str>| {
        rendered
            .mcp_tool
            .iter()
            .any(|(e, m)| e == event && matcher.is_none_or(|want| m.as_deref() == Some(want)))
    };
    let fired = |event: &str| server.contains(event) || record.contains(event);
    let mut rows: Vec<Entry> = HOOK_EVENTS
        .iter()
        .map(|event| Entry {
            event: (*event).to_owned(),
            rendered: renders(event, None),
            fired: fired(event),
        })
        .collect();
    rows.extend(["clear", "compact"].map(|matcher| Entry {
        event: format!("SessionStart:{matcher}"),
        rendered: renders("SessionStart", Some(matcher)),
        fired: false,
    }));
    rows
}

/// `text` with the run directory replaced, so no scratch path reaches a result.
fn scrub(text: &str, run_dir: &Path) -> String {
    text.replace(&run_dir.to_string_lossy().into_owned(), "<run>")
}

fn read_or_empty(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// Copies the logs and the rendered files to `target/probes/p7`, for the
/// maintainer; nothing there is committed.
fn keep_evidence(project: &Project, stream: Option<&Path>) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/probes/p7");
    drop(fs::create_dir_all(&dir));
    let mut files = vec![
        project.hook_settings(),
        project.mcp_json(),
        project.server_log(),
        project.record_log(),
        project.debug_log(),
    ];
    files.extend(stream.map(Path::to_path_buf));
    for file in files {
        if let Some(name) = file.file_name() {
            drop(fs::copy(&file, dir.join(name)));
        }
    }
    dir
}

/// The result's notes: counts, keys and grim's own refusal words; no transcript text.
fn notes(sessions: u32, server_key: Option<&str>, refusal: Option<&str>) -> String {
    let mut notes = format!(
        "{sessions} headless session, cap {BUDGET_USD} USD, model sonnet; the handlers name server {HANDLER_SERVER}, grim wrote key {server_key:?}."
    );
    if let Some(refusal) = refusal {
        notes.push_str(" grim refused: ");
        notes.push_str(refusal);
    }
    notes.truncate(notes.floor_char_boundary(1_900));
    notes
}

/// The rendered `hooks` object, without the run directory.
fn fragment(settings: &Value, run_dir: &Path) -> Value {
    let hooks = settings.get("hooks").cloned().unwrap_or(Value::Null);
    serde_json::from_str(&scrub(&hooks.to_string(), run_dir)).unwrap_or(Value::Null)
}

/// The per-event rows of the result: the verdict inputs and where each fired.
fn event_rows(
    observations: &Observations,
    server: &BTreeSet<String>,
    record: &BTreeSet<String>,
) -> Vec<Value> {
    let rows = observations.entries.iter();
    rows.map(|e| {
        json!({
            "event": e.event,
            "rendered": e.rendered,
            "fired": e.fired,
            "fired_mcp_tool": server.contains(&e.event),
            "fired_record": record.contains(&e.event),
        })
    })
    .collect()
}

/// Hook responses per event, as the client's own stream counts them.
fn stream_hook_responses(transcript: Option<&Transcript>) -> BTreeMap<String, u64> {
    let mut counts = BTreeMap::new();
    for event in transcript.into_iter().flat_map(|t| &t.events) {
        if let Event::Hook(line) = event
            && line.subtype == "hook_response"
        {
            *counts.entry(line.event.clone()).or_insert(0) += 1;
        }
    }
    counts
}

#[test]
#[ignore = "live probe: needs HEX_PROBE_LIVE=1 and HEX_PROBE_SCRATCH"]
fn run() {
    let scratch = live::require_opt_in();
    if let Err(missing) = require_tools(&["claude", "grim", "docker"]) {
        panic!("{missing}");
    }
    let probe_bin = probe_server_bin().unwrap_or_else(|message| panic!("{message}"));
    let started = Instant::now();
    let project = Project::build(&Spec::new(scratch, probe_bin)).expect("the probe project builds");
    let report = project.report();
    let failure = report.failure();
    // A refused build or install is an answer; a registry failure is not.
    assert!(
        report.release_ok() || failure.is_some_and(|step| step.command.contains("grim build")),
        "the kit could not be released to the local registry: {}",
        failure.map_or_else(String::new, Step::output)
    );
    let run_dir = project.run_dir().to_path_buf();
    let refusal = failure.map(|step| {
        let output = step.output();
        format!("{}: {}", step.command, scrub(output.trim(), &run_dir))
    });
    let settings: Value =
        serde_json::from_str(&read_or_empty(&project.hook_settings())).unwrap_or(Value::Null);
    let server_key = project
        .mcp_server_keys()
        .ok()
        .and_then(|keys| keys.into_iter().next());

    let session = report.install_ok().then(|| {
        let mut headless = HeadlessRun::new(PROMPT, &ALLOWED_TOOLS, BUDGET_USD, WALL_CAP);
        headless.model = Some("sonnet".to_owned());
        headless.start(&project).expect("claude ran")
    });
    let evidence = keep_evidence(&project, session.as_ref().map(|o| o.stream_path.as_path()));

    let rendered = rendered(&settings);
    let (server, record) = logged_events(
        &read_or_empty(&project.server_log()),
        &read_or_empty(&project.record_log()),
    );
    let observations = Observations {
        build_ok: report.build_ok(),
        install_ok: report.install_ok(),
        entries: entries(&rendered, &server, &record),
        async_rewake_rendered: rendered.async_rewake_on_stop,
    };
    let decision = decide(&observations);
    let transcript = session.as_ref().map(|output| &output.transcript);
    let outcome = transcript.and_then(Transcript::outcome);
    let sessions = u32::from(session.is_some());

    let notes = notes(sessions, server_key.as_deref(), refusal.as_deref());
    let result = ProbeResult {
        schema_version: SCHEMA_VERSION,
        probe: "P-7".to_owned(),
        question: "Does grim render a native mcp_tool handler for every console hook event, the claude.event overrides and an asyncRewake entry on Stop, and does each triggerable entry fire?".to_owned(),
        client: "claude-code".to_owned(),
        client_version: client_version(),
        platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        run_at: now_rfc3339(),
        method: Method::Headless,
        runs: sessions,
        observations: json!({
            "server_key": server_key,
            "handler_server": HANDLER_SERVER,
            "build_ok": observations.build_ok,
            "release_ok": report.release_ok(),
            "install_ok": observations.install_ok,
            "async_rewake_rendered": observations.async_rewake_rendered,
            "events": event_rows(&observations, &server, &record),
            "stream_hook_responses": stream_hook_responses(transcript),
            "mcp_servers": transcript.and_then(Transcript::init).map(|init| init.mcp_servers.clone()),
            "session_exit": session.as_ref().map(|o| json!({"code": o.exit.code, "timed_out": o.exit.timed_out})),
            "session_result": outcome.map(|o| json!({"subtype": o.subtype, "is_error": o.is_error, "num_turns": o.num_turns})),
            "tool_uses": transcript.map(|t| t.tool_uses().map(|u| u.name.clone()).collect::<Vec<_>>()),
            "grim_refusal": refusal,
            "rendered_fragment": fragment(&settings, &run_dir),
        }),
        pass: decision == Decision::McpTool,
        decision: decision.as_str().to_owned(),
        estimate: false,
        unverified_platforms: Vec::new(),
        cost: Cost {
            sessions,
            usd_cap: BUDGET_USD,
            wall_s: started.elapsed().as_secs(),
        },
        notes,
    };
    let results = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/probes/results");
    fs::create_dir_all(&results).expect("the results directory");
    let written = write_result(&results, &result).expect("the result is written");
    eprintln!(
        "P-7: decision {}, usd {:?}, wrote {}, evidence {}",
        result.decision,
        outcome.and_then(|o| o.cost_usd),
        written.display(),
        evidence.display()
    );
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

#[cfg(test)]
mod tests {
    use super::*;

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn rendered_reads_mcp_tool_handlers_matchers_and_the_rewake_entry() {
        let settings = json!({"hooks": {
            "SessionStart": [
                {"matcher": "clear", "hooks": [{"type": "mcp_tool", "server": "s", "tool": "t"}]},
                {"hooks": [{"type": "command", "command": "x"}]}
            ],
            "Stop": [{"hooks": [
                {"type": "mcp_tool", "server": "s", "tool": "t"},
                {"type": "command", "command": "w", "asyncRewake": true}
            ]}],
            "PreToolUse": [{"hooks": [{"type": "command", "command": "x", "asyncRewake": true}]}]
        }});
        let got = rendered(&settings);
        assert_eq!(
            got.mcp_tool,
            [
                ("SessionStart".to_owned(), Some("clear".to_owned())),
                ("Stop".to_owned(), None)
            ]
        );
        assert!(got.async_rewake_on_stop);
        assert!(
            !rendered(&json!({"hooks": {"Stop": [{"hooks": [{"type": "command"}]}]}}))
                .async_rewake_on_stop
        );
        assert_eq!(rendered(&json!({})), Rendered::default());
    }

    #[test]
    fn logged_events_split_server_and_record_lines_and_skip_garbage() {
        let server = "{\"tool\":\"hex_hook_ingest\",\"args\":{\"event\":\"PreToolUse\"}}\nnot json\n{\"args\":{}}\n";
        let record = "{\"input\":{\"native_event\":\"SessionStart\"}}\n{\"input\":\"text\"}\n";
        let (s, r) = logged_events(server, record);
        assert_eq!((s, r), (set(&["PreToolUse"]), set(&["SessionStart"])));
    }

    #[test]
    fn entries_cover_the_table_and_decide_to_mcp_tool_when_all_triggerable_fire() {
        let rendered = Rendered {
            mcp_tool: HOOK_EVENTS
                .iter()
                .map(|e| {
                    (
                        (*e).to_owned(),
                        (*e == "SessionStart").then(|| "clear".to_owned()),
                    )
                })
                .chain([("SessionStart".to_owned(), Some("compact".to_owned()))])
                .collect(),
            async_rewake_on_stop: true,
        };
        let fired: Vec<&str> = MUST_FIRE.to_vec();
        let (server, record) = (set(&fired), set(&["SessionStart"]));
        let rows = entries(&rendered, &server, &record);
        assert_eq!(rows.len(), HOOK_EVENTS.len() + 2);
        let observations = Observations {
            build_ok: true,
            install_ok: true,
            entries: rows,
            async_rewake_rendered: true,
        };
        assert_eq!(decide(&observations), Transport::McpTool);
    }

    #[test]
    fn a_client_that_fires_only_the_record_entry_for_session_start_still_counts_it() {
        let rendered = Rendered {
            mcp_tool: vec![("SessionStart".to_owned(), Some("clear".to_owned()))],
            async_rewake_on_stop: false,
        };
        let rows = entries(&rendered, &set(&[]), &set(&["SessionStart"]));
        let row = rows.iter().find(|e| e.event == "SessionStart").unwrap();
        assert!(row.rendered && row.fired);
        let stop = rows.iter().find(|e| e.event == "Stop").unwrap();
        assert!(!stop.rendered && !stop.fired);
        let clear = rows
            .iter()
            .find(|e| e.event == "SessionStart:clear")
            .unwrap();
        assert!(clear.rendered && !clear.fired);
    }
}
