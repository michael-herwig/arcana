//! The JSON Schemas of every versioned interface, generated from the Rust
//! types and committed under `crates/hex/schemas/`. A schema file carries
//! `x-schema-version`. A change that removes, renames or retypes a field, or
//! tightens a limit, must raise that version; [`breaking_changes`] says what
//! counts, and [`write_all`] refuses to overwrite a file otherwise.

use std::fs;
use std::path::Path;

use schemars::JsonSchema;
use serde_json::{Map, Value, json};

use super::error::ErrorBody;
use super::model::{
    CommentEvent, ConsolePrefs, HookInput, IdleProbe, InboxItem, Registration, SessionLock,
};
use super::proto::{Ack, ClientEnvelope, ServerEnvelope};
use crate::mcp::schema::{
    CommentReplyInput, CommentReplyOutput, CommentResolveInput, CommentResolveOutput,
    ConsoleLinkInput, ConsoleLinkOutput, ConsoleWaitInput, ConsoleWaitOutput, InboxAckInput,
    InboxAckOutput, InboxInput, InboxOutput, RecordCheckInput, RecordCheckOutput,
};

/// The key a schema file carries its interface version under.
pub const VERSION_KEY: &str = "x-schema-version";

/// Schema files in the directory that another test owns; they are not orphans.
const FOREIGN: [&str; 2] = ["idle-probe.v1.json", "probe-result.v1.json"];

/// One schema file: its name, the interface version and the schema itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// File name under the schemas directory.
    pub file: &'static str,
    /// Version of the interface, including `x-schema-version` in the schema.
    pub version: u32,
    /// The schema.
    pub schema: Value,
}

fn entry<T: JsonSchema>(file: &'static str, version: u32) -> Entry {
    let mut schema = serde_json::to_value(schemars::schema_for!(T)).unwrap_or(Value::Null);
    if let Value::Object(map) = &mut schema {
        map.insert(VERSION_KEY.to_owned(), Value::from(version));
    }
    Entry {
        file,
        version,
        schema,
    }
}

/// Every schema of the console interfaces, in file-name order.
#[must_use]
pub fn all() -> Vec<Entry> {
    let wire = super::proto::SCHEMA_VERSION;
    let run = super::model::SCHEMA_VERSION;
    let tool = crate::mcp::schema::SCHEMA_VERSION;
    let hook_output = Entry {
        file: "tool-hex_hook_ingest-output.json",
        version: tool,
        schema: json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "title": "HookIngestOutput",
            "description": "The JSON object the client reads as hook output, or empty text. It has no schema_version: the client owns that object.",
            "type": "object",
            "x-schema-version": tool,
        }),
    };
    let mut entries = vec![
        entry::<Ack>("ws-ack.json", wire),
        entry::<ClientEnvelope>("ws-client-envelope.json", wire),
        entry::<ServerEnvelope>("ws-server-envelope.json", wire),
        entry::<ErrorBody>("error-body.json", super::error::SCHEMA_VERSION),
        entry::<CommentEvent>("run-comment-event.json", run),
        entry::<InboxItem>("run-inbox-item.json", run),
        entry::<Registration>("run-registration.json", run),
        entry::<SessionLock>("run-session-lock.json", run),
        entry::<ConsolePrefs>("run-console-prefs.json", run),
        entry::<IdleProbe>("run-idle-probe.json", run),
        entry::<HookInput>("hook-input.json", super::model::HOOK_INPUT_VERSION),
        entry::<ConsoleLinkInput>("tool-hex_console_link-input.json", tool),
        entry::<ConsoleLinkOutput>("tool-hex_console_link-output.json", tool),
        entry::<InboxInput>("tool-hex_inbox-input.json", tool),
        entry::<InboxOutput>("tool-hex_inbox-output.json", tool),
        entry::<InboxAckInput>("tool-hex_inbox_ack-input.json", tool),
        entry::<InboxAckOutput>("tool-hex_inbox_ack-output.json", tool),
        entry::<CommentReplyInput>("tool-hex_comment_reply-input.json", tool),
        entry::<CommentReplyOutput>("tool-hex_comment_reply-output.json", tool),
        entry::<CommentResolveInput>("tool-hex_comment_resolve-input.json", tool),
        entry::<CommentResolveOutput>("tool-hex_comment_resolve-output.json", tool),
        entry::<RecordCheckInput>("tool-hex_record_check-input.json", tool),
        entry::<RecordCheckOutput>("tool-hex_record_check-output.json", tool),
        hook_output,
        entry::<ConsoleWaitInput>("tool-hex_console_wait-input.json", tool),
        entry::<ConsoleWaitOutput>("tool-hex_console_wait-output.json", tool),
    ];
    entries.sort_by_key(|entry| entry.file);
    entries
}

/// The text of a schema file: pretty JSON and a trailing newline.
#[must_use]
pub fn render(schema: &Value) -> String {
    let mut text = serde_json::to_string_pretty(schema).unwrap_or_default();
    text.push('\n');
    text
}

/// Everything in `new` that a client of `old` could not cope with: a removed
/// or retyped property, a newly required one, a removed enum value or union
/// variant, a changed constant or reference, a tightened limit. Adding an
/// optional property or a variant is not listed.
#[must_use]
pub fn breaking_changes(old: &Value, new: &Value) -> Vec<String> {
    let mut found = Vec::new();
    compare(old, new, "#", &mut found);
    found
}

const MAXIMA: [&str; 4] = ["maximum", "maxLength", "maxItems", "maxProperties"];
const MINIMA: [&str; 4] = ["minimum", "minLength", "minItems", "minProperties"];

fn compare(old: &Value, new: &Value, at: &str, found: &mut Vec<String>) {
    let (Value::Object(old), Value::Object(new)) = (old, new) else {
        return;
    };
    for key in ["type", "const", "$ref"] {
        if old.get(key) != new.get(key) && old.contains_key(key) {
            found.push(format!("{at}: `{key}` changed"));
        }
    }
    compare_maps(old, new, "properties", at, found);
    compare_maps(old, new, "$defs", at, found);
    compare_required(old, new, at, found);
    compare_enum(old, new, at, found);
    for key in ["oneOf", "anyOf", "allOf"] {
        compare_alternatives(old, new, key, at, found);
    }
    for key in ["items", "additionalProperties"] {
        if let (Some(a), Some(b)) = (old.get(key), new.get(key)) {
            compare(a, b, &format!("{at}/{key}"), found);
        }
    }
    for key in MAXIMA {
        tightened(old, new, key, at, found, |old, new| new < old);
    }
    for key in MINIMA {
        tightened(old, new, key, at, found, |old, new| new > old);
    }
}

fn compare_maps(
    old: &Map<String, Value>,
    new: &Map<String, Value>,
    key: &str,
    at: &str,
    found: &mut Vec<String>,
) {
    let Some(Value::Object(old_map)) = old.get(key) else {
        return;
    };
    let new_map = match new.get(key) {
        Some(Value::Object(map)) => Some(map),
        _ => None,
    };
    for (name, old_value) in old_map {
        match new_map.and_then(|map| map.get(name)) {
            Some(new_value) => compare(old_value, new_value, &format!("{at}/{key}/{name}"), found),
            None => found.push(format!("{at}: `{key}` lost `{name}`")),
        }
    }
}

fn names(map: &Map<String, Value>) -> Vec<&str> {
    match map.get("required") {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn compare_required(
    old: &Map<String, Value>,
    new: &Map<String, Value>,
    at: &str,
    found: &mut Vec<String>,
) {
    let before = names(old);
    for name in names(new) {
        if !before.contains(&name) {
            found.push(format!("{at}: `{name}` is now required"));
        }
    }
}

fn compare_enum(
    old: &Map<String, Value>,
    new: &Map<String, Value>,
    at: &str,
    found: &mut Vec<String>,
) {
    let Some(Value::Array(before)) = old.get("enum") else {
        return;
    };
    let after = match new.get("enum") {
        Some(Value::Array(items)) => items.as_slice(),
        _ => &[],
    };
    for value in before {
        if !after.contains(value) {
            found.push(format!("{at}: enum lost {value}"));
        }
    }
}

fn compare_alternatives(
    old: &Map<String, Value>,
    new: &Map<String, Value>,
    key: &str,
    at: &str,
    found: &mut Vec<String>,
) {
    let Some(Value::Array(before)) = old.get(key) else {
        return;
    };
    let after = match new.get(key) {
        Some(Value::Array(items)) => items.as_slice(),
        _ => &[],
    };
    for (index, variant) in before.iter().enumerate() {
        let kept = after
            .iter()
            .any(|candidate| breaking_changes(variant, candidate).is_empty());
        if !kept {
            found.push(format!(
                "{at}: `{key}` variant {index} was removed or changed"
            ));
        }
    }
}

fn tightened(
    old: &Map<String, Value>,
    new: &Map<String, Value>,
    key: &str,
    at: &str,
    found: &mut Vec<String>,
    narrower: fn(f64, f64) -> bool,
) {
    let after = new.get(key).and_then(Value::as_f64);
    match (old.get(key).and_then(Value::as_f64), after) {
        (Some(before), Some(after)) if narrower(before, after) => {
            found.push(format!("{at}: `{key}` tightened from {before} to {after}"));
        }
        (None, Some(_)) => found.push(format!("{at}: `{key}` was added")),
        _ => {}
    }
}

/// A committed schema file that disagrees with its type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drift {
    /// The file does not exist.
    Missing(String),
    /// The file differs from the generated schema, and the change is compatible.
    Stale(String),
    /// The change is breaking and `x-schema-version` did not rise.
    Breaking(String, Vec<String>),
    /// A file in the directory belongs to no type.
    Orphan(String),
}

/// Compares every committed file in `dir` with what the types generate.
#[must_use]
pub fn drift(dir: &Path) -> Vec<Drift> {
    let entries = all();
    let mut found = Vec::new();
    for entry in &entries {
        let Ok(text) = fs::read_to_string(dir.join(entry.file)) else {
            found.push(Drift::Missing(entry.file.to_owned()));
            continue;
        };
        if text == render(&entry.schema) {
            continue;
        }
        let old: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let breaking = unbumped(&old, entry);
        if breaking.is_empty() {
            found.push(Drift::Stale(entry.file.to_owned()));
        } else {
            found.push(Drift::Breaking(entry.file.to_owned(), breaking));
        }
    }
    if let Ok(listing) = fs::read_dir(dir) {
        let mut orphans: Vec<String> = listing
            .filter_map(|item| item.ok()?.file_name().into_string().ok())
            .filter(|name| {
                Path::new(name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
                    && !FOREIGN.contains(&name.as_str())
                    && !entries.iter().any(|entry| entry.file == name)
            })
            .collect();
        orphans.sort();
        found.extend(orphans.into_iter().map(Drift::Orphan));
    }
    found
}

/// The breaking changes of `entry` against the committed `old` schema, or
/// nothing when `x-schema-version` rose.
fn unbumped(old: &Value, entry: &Entry) -> Vec<String> {
    let before = old.get(VERSION_KEY).and_then(Value::as_u64).unwrap_or(0);
    if u64::from(entry.version) > before {
        return Vec::new();
    }
    breaking_changes(old, &entry.schema)
}

/// Writes every schema to `dir`, refusing a breaking change without a version bump.
///
/// # Errors
/// The first breaking unbumped change, or an I/O error.
pub fn write_all(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let entries = all();
    for entry in &entries {
        let path = dir.join(entry.file);
        if let Ok(text) = fs::read_to_string(&path)
            && let Ok(old) = serde_json::from_str::<Value>(&text)
        {
            let breaking = unbumped(&old, entry);
            if !breaking.is_empty() {
                return Err(format!(
                    "{}: breaking change without a version bump: {}",
                    entry.file,
                    breaking.join("; ")
                ));
            }
        }
        fs::write(&path, render(&entry.schema)).map_err(|error| error.to_string())?;
    }
    Ok(())
}
