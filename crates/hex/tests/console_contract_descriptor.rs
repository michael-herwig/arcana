//! Contract tests of the grim artifacts that ship the console: the MCP
//! descriptor, the hook artifact, the `hex-console` bundle and the publish
//! entries.
//!
//! Contracts: C-2913 and its 2026-12-05 amendment (descriptor exactly as
//! recorded; `timeout = 86460000` only when the build lists
//! `hex_console_wait`), C-3040 and C-3041 (schema 2 `mcp_tool` handlers, one
//! per event, with `server` the client key grim gives the descriptor),
//! C-3055 (the `Stop` `asyncRewake` command entry only when `chosen` is
//! `asyncRewake`), C-005, C-008. Whether the idle rung is built is read from
//! `crates/hex/data/idle-probe.json` at test time and fails naming the file
//! while it is absent. `grim build` over each artifact runs in
//! `task hex:verify`, not here.

use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};
use toml::Value as Toml;

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{Server, TempRepo, crate_dir, idle_probe_chosen};

/// The longest wait the tool takes, in seconds (C-3072 `timeout_s`).
const MAX_WAIT_S: i64 = 86_400;

/// The formula of the amendment: the tool's maximum in milliseconds plus 60,000.
const FORMULA_MS: i64 = MAX_WAIT_S * 1_000 + 60_000;

fn hex_dir() -> PathBuf {
    crate_dir()
        .parent()
        .and_then(std::path::Path::parent)
        .unwrap_or_else(|| panic!("the crate sits two levels under the repository root"))
        .join("hex")
}

fn load(rel: &str) -> Toml {
    let path = hex_dir().join(rel);
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("C-008: {} is unreadable: {error}", path.display()));
    toml::from_str(&text)
        .unwrap_or_else(|error| panic!("C-008: {} is not TOML: {error}", path.display()))
}

fn raw(rel: &str) -> String {
    fs::read_to_string(hex_dir().join(rel)).unwrap_or_default()
}

fn at<'a>(value: &'a Toml, path: &[&str]) -> Option<&'a Toml> {
    path.iter().try_fold(value, |node, key| node.get(key))
}

fn string(value: &Toml, path: &[&str]) -> String {
    at(value, path)
        .and_then(Toml::as_str)
        .unwrap_or_else(|| panic!("C-008: `{}` is missing or not a string", path.join(".")))
        .to_owned()
}

fn chosen() -> String {
    idle_probe_chosen().unwrap_or_else(|message| panic!("C-3055/C-005: {message}"))
}

fn launch_prefix() -> Vec<String> {
    ["package", "exec"]
        .iter()
        .map(|part| (*part).to_owned())
        .chain([
            format!("ocx.sh/arcana/hex:{}", env!("CARGO_PKG_VERSION")),
            "--".to_owned(),
        ])
        .collect()
}

// --- C-2913: the MCP descriptor -------------------------------------------------------

/// C-2913, C-008: `hex/hex-mcp.toml` exactly as the record shows.
#[test]
fn c2913_descriptor_matches_the_record() {
    let doc = load("hex-mcp.toml");
    assert_eq!(
        string(&doc, &["description"]),
        "Hex records, state and gates over MCP, served by the hex binary from the ocx package ocx.sh/arcana/hex."
    );
    assert_eq!(string(&doc, &["summary"]), "hex as an MCP server");
    assert_eq!(
        string(&doc, &["repository"]),
        "https://github.com/michael-herwig/arcana"
    );
    assert_eq!(string(&doc, &["server", "transport"]), "stdio");
    assert_eq!(string(&doc, &["server", "command"]), "ocx");
    let args: Vec<String> = at(&doc, &["server", "args"])
        .and_then(Toml::as_array)
        .unwrap_or_else(|| panic!("C-2913: server.args"))
        .iter()
        .filter_map(|arg| arg.as_str().map(str::to_owned))
        .collect();
    let mut expected = launch_prefix();
    expected.extend(["hex".to_owned(), "mcp".to_owned()]);
    assert_eq!(
        args, expected,
        "C-2913/C-2902: the pinned launch form of the workspace version"
    );
}

/// C-2913 amendment, C-3055: `timeout = 86460000` is present exactly when `chosen` is `wait_call`.
#[test]
fn c2913_timeout_is_set_only_for_the_wait_call_rung() {
    let doc = load("hex-mcp.toml");
    let chosen = chosen();
    let timeout = at(&doc, &["timeout"]).or_else(|| at(&doc, &["server", "timeout"]));
    if chosen == "wait_call" {
        let value = timeout.and_then(Toml::as_integer).unwrap_or_else(|| {
            panic!("C-2913: the build lists hex_console_wait, so `timeout` must be set")
        });
        assert!(
            value >= FORMULA_MS,
            "C-2913: timeout {value} is below the formula {FORMULA_MS}"
        );
        assert_eq!(
            value, 86_460_000,
            "C-2913: the formula with the 1 to 86,400 s range"
        );
    } else {
        assert!(
            timeout.is_none(),
            "C-2913: no `timeout` unless hex_console_wait is listed (chosen `{chosen}`): {timeout:?}"
        );
    }
}

/// C-2913 amendment: the descriptor `timeout` is present exactly when the built server lists `hex_console_wait`.
#[test]
fn c2913_timeout_matches_what_the_built_server_lists() {
    let doc = load("hex-mcp.toml");
    let has_timeout = at(&doc, &["timeout"])
        .or_else(|| at(&doc, &["server", "timeout"]))
        .is_some();
    let repo = TempRepo::new();
    let mut server = Server::start(&repo, &[]).unwrap_or_else(|error| panic!("{error}"));
    server
        .initialize()
        .unwrap_or_else(|error| panic!("{error}"));
    let frame = server
        .rpc("tools/list", &json!({}))
        .unwrap_or_else(|error| panic!("{error}"));
    let lists_wait = frame["result"]["tools"].as_array().is_some_and(|tools| {
        tools
            .iter()
            .any(|tool| tool["name"] == json!("hex_console_wait"))
    });
    assert_eq!(
        has_timeout, lists_wait,
        "C-2913: `timeout` present ({has_timeout}) must equal hex_console_wait listed ({lists_wait}); present without the tool or absent with it both fail"
    );
}

// --- C-3040, C-3041, C-3055: the hook artifact ------------------------------------------

struct Entry {
    id: String,
    event: String,
    matcher: Option<String>,
    handler: Option<Toml>,
    argv: Option<Vec<String>>,
    command: Option<String>,
    async_rewake: bool,
    timeout: Option<i64>,
}

fn entries() -> Vec<Entry> {
    let doc = load("hex-console-hooks/hook.toml");
    assert_eq!(
        at(&doc, &["schema"]).and_then(Toml::as_integer),
        Some(2),
        "C-3040: schema 2"
    );
    assert_eq!(string(&doc, &["name"]), "hex-console-hooks");
    at(&doc, &["hooks"])
        .and_then(Toml::as_array)
        .unwrap_or_else(|| panic!("C-3040: no [[hooks]]"))
        .iter()
        .map(|hook| Entry {
            id: hook
                .get("id")
                .and_then(Toml::as_str)
                .unwrap_or_default()
                .to_owned(),
            event: hook
                .get("event")
                .or_else(|| at(hook, &["claude", "event"]))
                .and_then(Toml::as_str)
                .unwrap_or_else(|| panic!("C-3041: a hook without an event: {hook}"))
                .to_owned(),
            matcher: hook
                .get("matcher")
                .and_then(Toml::as_str)
                .map(str::to_owned),
            handler: at(hook, &["claude", "handler"]).cloned(),
            argv: hook.get("argv").and_then(Toml::as_array).map(|list| {
                list.iter()
                    .filter_map(|part| part.as_str().map(str::to_owned))
                    .collect()
            }),
            command: hook
                .get("command")
                .and_then(Toml::as_str)
                .map(str::to_owned),
            async_rewake: at(hook, &["claude", "asyncRewake"])
                .and_then(Toml::as_bool)
                .unwrap_or(false),
            timeout: hook.get("timeout").and_then(Toml::as_integer),
        })
        .collect()
}

/// The argv of the two witness command entries: `adr_0030` witness route amendment, item 1, and plan C-021.
fn witness_argv(event: &str) -> Vec<String> {
    let mut argv = vec!["ocx".to_owned()];
    argv.extend(launch_prefix());
    argv.extend(["hex".to_owned(), "hook".to_owned(), event.to_owned()]);
    argv
}

/// The two entries the witness route amendment turns into command handlers: `UserPromptSubmit`, and `PostToolUse` matched `AskUserQuestion`.
fn is_witness_entry(entry: &Entry) -> bool {
    (entry.event == "UserPromptSubmit" && entry.matcher.is_none())
        || (entry.event == "PostToolUse" && entry.matcher.as_deref() == Some("AskUserQuestion"))
}

/// The launch `SessionStart` command entry: it prints the console link, so it is a command handler besides the two witness entries. It has no matcher, because grim matches `matcher` against `tool_name`, which a `SessionStart` payload lacks; `hex hook` reads the source itself.
fn is_launch_entry(entry: &Entry) -> bool {
    entry.id == "session-start-launch" && entry.event == "SessionStart" && entry.matcher.is_none()
}

/// The client key grim gives an MCP artifact is the artifact's name: the P-7 probe recorded the rule.
fn expected_server_key() -> String {
    let path = crate_dir().join("tests/probes/results/p-7.json");
    let probe: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap_or_default())
        .unwrap_or_else(|error| panic!("C-005: {}: {error}", path.display()));
    assert_eq!(
        probe.get("decision"),
        Some(&json!("mcp_tool")),
        "C-005: p-7 chose mcp_tool handlers"
    );
    assert_eq!(
        probe.pointer("/observations/server_key"),
        Some(&json!("hex-probe-mcp")),
        "C-005: grim keyed the probe descriptor `hex-probe-mcp` after its name"
    );
    "hex-mcp".to_owned()
}

const EVENTS: [&str; 10] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PostToolBatch",
    "Stop",
    "SubagentStart",
    "SubagentStop",
    "Notification",
];

/// C-3040, C-3041, C-005: one `mcp_tool` handler per event, at the descriptor's key, calling `hex_hook_ingest`.
#[test]
fn c3040_every_event_has_an_mcp_tool_handler_at_the_descriptors_key() {
    let key = expected_server_key();
    let entries = entries();
    for event in EVENTS {
        let handlers: Vec<&Entry> = entries
            .iter()
            .filter(|entry| entry.event == event && entry.handler.is_some())
            .collect();
        if event == "UserPromptSubmit" {
            assert!(
                handlers.is_empty(),
                "adr_0030 witness route amendment, item 1: UserPromptSubmit is a command entry, not mcp_tool"
            );
            continue;
        }
        assert!(
            !handlers.is_empty(),
            "C-3041: no mcp_tool handler for {event}"
        );
        for entry in handlers {
            let handler = entry.handler.as_ref().unwrap_or_else(|| panic!("handler"));
            assert_eq!(string(handler, &["type"]), "mcp_tool", "C-3040: {event}");
            assert_eq!(
                string(handler, &["server"]),
                key,
                "C-3040: {event} server is grim's key for hex-mcp"
            );
            assert_eq!(
                string(handler, &["tool"]),
                "hex_hook_ingest",
                "C-3040: {event}"
            );
            assert_eq!(
                string(handler, &["onFailure"]),
                "continue",
                "C-3040: {event}"
            );
            assert_eq!(
                at(handler, &["timeout"]).and_then(Toml::as_integer),
                Some(3),
                "C-3040: {event} timeout 3 s"
            );
            assert_eq!(
                at(handler, &["input", "v"]).and_then(Toml::as_integer),
                Some(1),
                "C-3041: {event} v"
            );
            assert_eq!(
                string(handler, &["input", "event"]),
                event,
                "C-3041: input.event names the event"
            );
            assert_eq!(
                string(handler, &["input", "session_id"]),
                "${session_id}",
                "C-3041: {event}"
            );
        }
    }
}

/// C-3041: the per-event input templates and matchers of the table.
#[test]
fn c3041_input_templates_and_matchers_follow_the_table() {
    let entries = entries();
    let input = |event: &str, matcher: Option<&str>| -> Toml {
        entries
            .iter()
            .find(|entry| {
                entry.event == event
                    && entry.matcher.as_deref() == matcher
                    && entry.handler.is_some()
            })
            .and_then(|entry| {
                at(
                    entry.handler.as_ref().unwrap_or_else(|| panic!("handler")),
                    &["input"],
                )
            })
            .cloned()
            .unwrap_or_else(|| panic!("C-3041: no handler for {event} with matcher {matcher:?}"))
    };
    for matcher in ["clear", "compact"] {
        assert_eq!(
            string(&input("SessionStart", Some(matcher)), &["source"]),
            "${source}",
            "C-3041: SessionStart {matcher}"
        );
    }
    let prompt = entries
        .iter()
        .find(|entry| entry.event == "UserPromptSubmit")
        .unwrap_or_else(|| panic!("C-3041: no UserPromptSubmit entry"));
    assert!(
        prompt.handler.is_none(),
        "adr_0030 witness route amendment, item 1: UserPromptSubmit carries no mcp_tool input"
    );
    assert_eq!(
        prompt.argv.as_deref(),
        Some(witness_argv("UserPromptSubmit").as_slice()),
        "adr_0030 witness route amendment, item 1 and C-021: `hex hook UserPromptSubmit` through ocx"
    );
    let pre = entries
        .iter()
        .find(|entry| entry.event == "PreToolUse" && entry.handler.is_some())
        .and_then(|entry| entry.handler.as_ref())
        .unwrap_or_else(|| panic!("PreToolUse"));
    for (field, template) in [
        ("path", "${tool_input.file_path}"),
        ("command", "${tool_input.command}"),
        ("prompt", "${tool_input.prompt}"),
        ("subagent_type", "${tool_input.subagent_type}"),
        ("tool_use_id", "${tool_use_id}"),
        ("tool_name", "${tool_name}"),
        ("cwd", "${cwd}"),
        ("agent_id", "${agent_id}"),
        ("agent_type", "${agent_type}"),
    ] {
        assert_eq!(
            string(pre, &["input", field]),
            template,
            "C-3041: PreToolUse {field}"
        );
    }
    let answer = entries
        .iter()
        .find(|entry| {
            entry.event == "PostToolUse" && entry.matcher.as_deref() == Some("AskUserQuestion")
        })
        .unwrap_or_else(|| panic!("C-3041: no PostToolUse entry for the question tool"));
    assert!(
        answer.handler.is_none(),
        "adr_0030 witness route amendment, item 1: the question entry carries no mcp_tool input"
    );
    assert_eq!(
        answer.argv.as_deref(),
        Some(witness_argv("PostToolUse").as_slice()),
        "adr_0030 witness route amendment, item 1 and C-021: `hex hook PostToolUse` through ocx"
    );
    assert!(
        entries.iter().any(|entry| entry.event == "PostToolUse"
            && entry.matcher.is_none()
            && entry.handler.is_some()),
        "adr_0030 witness route amendment, item 1: the generic PostToolUse stays mcp_tool"
    );
    let notification = entries
        .iter()
        .find(|entry| entry.event == "Notification" && entry.handler.is_some())
        .unwrap_or_else(|| panic!("Notification"));
    assert_eq!(
        notification.matcher.as_deref(),
        Some("idle_prompt|agent_needs_input|permission_prompt|agent_completed"),
        "C-3041: Notification matcher"
    );
    let stop = entries
        .iter()
        .find(|entry| entry.event == "Stop" && entry.handler.is_some())
        .and_then(|entry| entry.handler.as_ref())
        .unwrap_or_else(|| panic!("Stop"));
    assert_eq!(
        string(stop, &["input", "stop_hook_active"]),
        "${stop_hook_active}",
        "C-3041"
    );
}

/// C-3055 I1, C-3040: the `asyncRewake` `Stop` command entry exists only when `chosen` is `asyncRewake`; besides it, the only command entries are the two witness entries of the witness route amendment and the launch `SessionStart` entry.
#[test]
fn c3055_the_idle_command_entry_exists_only_for_the_async_rewake_rung() {
    let chosen = chosen();
    let entries = entries();
    let all_commands: Vec<&Entry> = entries
        .iter()
        .filter(|entry| entry.argv.is_some() || entry.command.is_some())
        .collect();
    let witness = all_commands
        .iter()
        .filter(|entry| is_witness_entry(entry))
        .count();
    assert_eq!(
        witness, 2,
        "adr_0030 witness route amendment, item 1: exactly the two witness command entries"
    );
    let commands: Vec<&Entry> = all_commands
        .into_iter()
        .filter(|entry| !is_witness_entry(entry) && !is_launch_entry(entry))
        .collect();
    let file = raw("hex-console-hooks/hook.toml");
    if chosen == "asyncRewake" {
        assert_eq!(
            commands.len(),
            1,
            "C-3040: one idle command entry besides the two witness entries"
        );
        let entry = commands[0];
        assert_eq!(entry.event, "Stop", "C-3055: the idle waiter rides on Stop");
        assert!(entry.async_rewake, "C-3055: asyncRewake = true");
        assert_eq!(entry.timeout, Some(3_600), "C-3055: the grim maximum");
        let mut expected = vec!["ocx".to_owned()];
        expected.extend(launch_prefix());
        expected.extend(["hex".to_owned(), "hook".to_owned(), "idle-wait".to_owned()]);
        assert_eq!(
            entry.argv.as_deref(),
            Some(expected.as_slice()),
            "C-3040: the 0029 launch form then `hook idle-wait`"
        );
        assert!(
            file.contains(&format!("ocx.sh/arcana/hex:{}", env!("CARGO_PKG_VERSION"))),
            "C-2902: the sixth pin site carries the literal"
        );
    } else {
        assert!(
            commands.is_empty(),
            "C-3055: no command entry unless chosen is asyncRewake (chosen `{chosen}`)"
        );
        assert!(
            !entries.iter().any(|entry| entry.async_rewake),
            "C-3055: no asyncRewake entry for `{chosen}`"
        );
        assert_eq!(
            file.matches("ocx.sh/arcana/hex:").count(),
            3,
            "C-2902 and the witness route amendment: only the two witness entries and the launch SessionStart entry carry the pin literal"
        );
    }
}

// --- C-008: bundle and publish entries ---------------------------------------------------

/// C-008: the bundle names exactly the descriptor and the hook artifact and tells the reader about `ocx` and `hex doctor`.
#[test]
fn c008_bundle_members_and_description() {
    let doc = load("hex-console.toml");
    let description = string(&doc, &["description"]);
    assert!(
        description.contains("ocx"),
        "C-008: the description says it needs ocx"
    );
    assert!(
        description.contains("hex doctor"),
        "C-008: the description says hex doctor runs once after install"
    );
    assert!(
        at(&doc, &["mcp", "hex-mcp"]).is_some(),
        "C-008: member hex-mcp under [mcp]"
    );
    assert!(
        at(&doc, &["hooks", "hex-console-hooks"]).is_some(),
        "C-008: member hex-console-hooks under [hooks]"
    );
    let table = doc.as_table().unwrap_or_else(|| panic!("table"));
    let members: usize = ["mcp", "hooks", "skills", "rules", "agents", "settings"]
        .iter()
        .filter_map(|kind| table.get(*kind).and_then(Toml::as_table))
        .map(toml::Table::len)
        .sum();
    assert_eq!(
        members, 2,
        "C-008: members are exactly hex-mcp and hex-console-hooks"
    );
}

/// C-008: `hex/publish.toml` carries the three entries.
#[test]
fn c008_publish_entries() {
    let doc = load("publish.toml");
    assert_eq!(
        string(&doc, &["repository_prefix"]),
        "michael-herwig/arcana",
        "CLAUDE.md: flat arcana namespace"
    );
    assert_eq!(string(&doc, &["mcp", "hex-mcp", "path"]), "hex-mcp.toml");
    assert_eq!(
        string(&doc, &["hooks", "hex-console-hooks", "path"]),
        "hex-console-hooks"
    );
    assert_eq!(
        string(&doc, &["bundles", "hex-console", "path"]),
        "hex-console.toml"
    );
    assert!(hex_dir().join("hex-mcp.toml").is_file());
    assert!(
        hex_dir()
            .join("hex-console-hooks")
            .join("hook.toml")
            .is_file()
    );
    assert!(hex_dir().join("hex-console.toml").is_file());
}

/// C-2913: the descriptor ships in the opt-in bundle only, never in `hex` or `hex-native`.
#[test]
fn c2913_the_descriptor_is_not_in_the_core_bundles() {
    for bundle in ["hex.toml", "hex-native.toml"] {
        let text = raw(bundle);
        assert!(
            !text.contains("hex-mcp"),
            "C-2913: {bundle} must not carry hex-mcp"
        );
        assert!(
            !text.contains("hex-console-hooks"),
            "C-008: {bundle} must not carry the console hooks"
        );
    }
}
