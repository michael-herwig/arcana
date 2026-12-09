//! The console hook file: two entries run `hex hook <event>` through `ocx`
//! (the witness is written only on the command route); every other entry is a
//! native `mcp_tool` handler. The pinned version is the crate's.

use std::path::Path;

use toml::Value;

const HOOK_TOML: &str = "../../hex/hex-console-hooks/hook.toml";

/// The command entries by id: the hook event and the matcher, if any.
const COMMAND_ENTRIES: &[(&str, &str, Option<&str>)] = &[
    (
        "session-start-launch",
        "SessionStart",
        Some("startup|resume"),
    ),
    ("user-prompt-submit", "UserPromptSubmit", None),
    (
        "post-tool-use-question",
        "PostToolUse",
        Some("AskUserQuestion"),
    ),
];

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn read() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(HOOK_TOML);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{} reads: {error}", path.display()))
}

fn entries() -> Vec<Value> {
    let table: Value =
        toml::from_str(&read()).unwrap_or_else(|error| panic!("hook.toml parses: {error}"));
    table
        .get("hooks")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("hook.toml has a hooks array"))
        .clone()
}

fn id(entry: &Value) -> &str {
    entry
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("an entry has an id"))
}

fn entry(id_: &str) -> Value {
    entries()
        .into_iter()
        .find(|e| id(e) == id_)
        .unwrap_or_else(|| panic!("entry {id_} exists"))
}

#[test]
fn the_command_entries_run_hex_hook_through_ocx_at_the_crate_version() {
    for (entry_id, event, _) in COMMAND_ENTRIES {
        let e = entry(entry_id);
        let argv: Vec<&str> = e
            .get("argv")
            .and_then(Value::as_array)
            .unwrap_or_else(|| panic!("{entry_id} is a command entry with an argv"))
            .iter()
            .map(|v| {
                v.as_str()
                    .unwrap_or_else(|| panic!("{entry_id}: argv holds strings"))
            })
            .collect();
        let package = format!("ocx.sh/arcana/hex:{VERSION}");
        assert_eq!(
            argv,
            [
                "ocx",
                "--offline",
                "package",
                "exec",
                package.as_str(),
                "--",
                "hex",
                "hook",
                event
            ],
            "{entry_id}: argv"
        );
    }
}

#[test]
fn the_command_entries_carry_their_event_matcher_and_on_failure() {
    for (entry_id, event, matcher) in COMMAND_ENTRIES {
        let e = entry(entry_id);
        let claude = e.get("claude");
        let found_event = e
            .get("event")
            .or_else(|| claude.and_then(|c| c.get("event")))
            .and_then(Value::as_str);
        assert_eq!(found_event, Some(*event), "{entry_id}: event");
        assert_eq!(
            e.get("matcher").and_then(Value::as_str),
            *matcher,
            "{entry_id}: matcher"
        );
        let on_failure = claude
            .and_then(|c| c.get("onFailure"))
            .and_then(Value::as_str);
        assert_eq!(on_failure, Some("continue"), "{entry_id}: onFailure");
    }
}

#[test]
fn every_other_entry_is_an_mcp_tool_handler() {
    let all = entries();
    let command_ids: Vec<&str> = all
        .iter()
        .filter(|e| e.get("argv").is_some())
        .map(id)
        .collect();
    let expected: Vec<&str> = COMMAND_ENTRIES
        .iter()
        .map(|(entry_id, _, _)| *entry_id)
        .collect();
    assert_eq!(
        command_ids, expected,
        "exactly the command entries are command entries"
    );
    for e in all.iter().filter(|e| e.get("argv").is_none()) {
        let kind = e
            .get("claude")
            .and_then(|c| c.get("handler"))
            .and_then(|h| h.get("type"))
            .and_then(Value::as_str);
        assert_eq!(kind, Some("mcp_tool"), "{}: handler type", id(e));
        let on_failure = e
            .get("claude")
            .and_then(|c| c.get("handler"))
            .and_then(|h| h.get("onFailure"))
            .and_then(Value::as_str);
        assert_eq!(on_failure, Some("continue"), "{}: onFailure", id(e));
    }
}

#[test]
fn the_file_never_says_it_has_no_command_entry() {
    let text = read();
    let lower = text.to_lowercase();
    assert!(
        !lower.contains("no command entry"),
        "a comment still says there is no command entry"
    );
    assert!(
        !lower.contains("carries no ocx package pin"),
        "a comment still says there is no pin"
    );
    let table: Value =
        toml::from_str(&text).unwrap_or_else(|error| panic!("hook.toml parses: {error}"));
    let description = table
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        description.contains("hex hook") && description.contains("ocx"),
        "the description names the `hex hook` entries that run through ocx: {description}"
    );
}
