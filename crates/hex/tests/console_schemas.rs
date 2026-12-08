//! The committed JSON Schemas match the Rust types that generate them, and a
//! breaking change to one needs a version bump. Run with `HEX_UPDATE_SCHEMAS=1`
//! to rewrite `crates/hex/schemas/`; the writer still refuses a breaking change
//! without a raised `x-schema-version`.

use hex::console::schemas::{self, Drift, VERSION_KEY};
use serde_json::{Value, json};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

#[test]
fn committed_schemas_match_the_types() {
    let dir = console_common::schemas_dir();
    if std::env::var_os("HEX_UPDATE_SCHEMAS").is_some() {
        schemas::write_all(&dir).unwrap_or_else(|error| panic!("{error}"));
    }
    let drift = schemas::drift(&dir);
    assert!(
        drift.is_empty(),
        "schemas drifted (run with HEX_UPDATE_SCHEMAS=1): {drift:#?}"
    );
}

#[test]
fn every_schema_names_its_version() {
    for entry in schemas::all() {
        assert_eq!(
            entry.schema.get(VERSION_KEY).and_then(Value::as_u64),
            Some(u64::from(entry.version)),
            "{} carries no {VERSION_KEY}",
            entry.file
        );
    }
}

#[test]
fn schema_file_names_are_unique() {
    let mut names: Vec<_> = schemas::all().into_iter().map(|entry| entry.file).collect();
    let before = names.len();
    names.dedup();
    assert_eq!(names.len(), before);
}

#[test]
fn a_changed_file_without_a_bump_is_breaking() {
    let old = json!({"type": "object", "properties": {"a": {"type": "string"}}, "required": ["a"]});
    let removed = json!({"type": "object", "properties": {}, "required": []});
    let retyped =
        json!({"type": "object", "properties": {"a": {"type": "integer"}}, "required": ["a"]});
    let more_required = json!({
        "type": "object",
        "properties": {"a": {"type": "string"}, "b": {"type": "string"}},
        "required": ["a", "b"]
    });
    let tightened = json!({"type": "object", "properties": {"a": {"type": "string", "maxLength": 3}}, "required": ["a"]});
    for (name, new) in [
        ("removed", removed),
        ("retyped", retyped),
        ("more required", more_required),
        ("tightened", tightened),
    ] {
        assert!(
            !schemas::breaking_changes(&old, &new).is_empty(),
            "{name} should be breaking"
        );
    }
}

#[test]
fn an_added_optional_property_is_compatible() {
    let old = json!({"type": "object", "properties": {"a": {"type": "string"}}, "required": ["a"]});
    let new = json!({
        "type": "object",
        "properties": {"a": {"type": "string"}, "b": {"type": "string"}},
        "required": ["a"]
    });
    assert_eq!(schemas::breaking_changes(&old, &new), Vec::<String>::new());
}

#[test]
fn a_removed_enum_value_or_variant_is_breaking() {
    let old = json!({"enum": ["a", "b"]});
    let new = json!({"enum": ["a"]});
    assert_ne!(schemas::breaking_changes(&old, &new), Vec::<String>::new());
    let old = json!({"oneOf": [{"const": "x"}, {"const": "y"}]});
    let new = json!({"oneOf": [{"const": "x"}]});
    assert_ne!(schemas::breaking_changes(&old, &new), Vec::<String>::new());
}

#[test]
fn a_loosened_limit_is_compatible() {
    let old = json!({"type": "string", "maxLength": 10});
    let new = json!({"type": "string", "maxLength": 20});
    assert_eq!(schemas::breaking_changes(&old, &new), Vec::<String>::new());
}

#[test]
fn the_writer_refuses_a_breaking_change_without_a_bump() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    schemas::write_all(dir.path()).unwrap_or_else(|error| panic!("{error}"));
    let entry = &schemas::all()[0];
    let path = dir.path().join(entry.file);
    // A committed file that claims a property the type no longer has.
    let mut old = entry.schema.clone();
    if let Value::Object(map) = &mut old {
        map.insert("type".to_owned(), json!("array"));
    }
    std::fs::write(&path, schemas::render(&old)).unwrap_or_else(|error| panic!("{error}"));
    let refused = schemas::write_all(dir.path());
    assert!(refused.is_err(), "a retyped root must be refused");
    assert!(
        schemas::drift(dir.path())
            .iter()
            .any(|drift| matches!(drift, Drift::Breaking(file, _) if file == entry.file))
    );
}

/// The wire surface and the required fields at the commit before T10 began
/// (`fixtures/t10/common/wire-baseline.json`, built from `git show` of that
/// commit's `crates/hex/schemas/`).
fn wire_baseline() -> Value {
    let text = console_common::t10_fixture("common/wire-baseline.json");
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("wire-baseline.json: {error}"))
}

fn strings(value: &Value, key: &str) -> Vec<String> {
    let mut list: Vec<String> = value
        .get(key)
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("the baseline has no `{key}` list"))
        .iter()
        .filter_map(|item| item.as_str().map(str::to_owned))
        .collect();
    list.sort();
    list
}

fn schema_named(file: &str) -> Value {
    schemas::all()
        .into_iter()
        .find(|entry| entry.file == file)
        .unwrap_or_else(|| panic!("{file} is not generated"))
        .schema
}

/// The `type` constants of an envelope schema's `oneOf` variants.
fn variant_types(schema: &Value) -> Vec<String> {
    let mut list: Vec<String> = schema
        .get("oneOf")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("the envelope has no oneOf"))
        .iter()
        .filter_map(|variant| {
            variant
                .pointer("/properties/type/const")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .collect();
    list.sort();
    list
}

fn enum_constants(schema: &Value, name: &str) -> Vec<String> {
    let mut list: Vec<String> = schema
        .pointer(&format!("/$defs/{name}/oneOf"))
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("{name} has no oneOf"))
        .iter()
        .filter_map(|variant| {
            variant
                .get("const")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .collect();
    list.sort();
    list
}

/// C-3491: choices, line comments, clarifications and decisions travel in the
/// shipped messages, so the interface lists below are exactly the ones that
/// existed before T10: no new MCP tool, WebSocket message, event type or close code.
#[test]
fn no_new_wire_message() {
    let baseline = wire_baseline();

    let mut on_disk: Vec<String> = std::fs::read_dir(console_common::schemas_dir())
        .unwrap_or_else(|error| panic!("{error}"))
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect();
    on_disk.sort();
    assert_eq!(
        on_disk,
        strings(&baseline, "files"),
        "a schema file appeared or went: a new tool, message or event type needs its own ADR"
    );

    let tools = |names: &[String]| -> Vec<String> {
        names
            .iter()
            .filter(|name| name.starts_with("tool-"))
            .cloned()
            .collect()
    };
    assert_eq!(
        tools(&on_disk),
        tools(&strings(&baseline, "files")),
        "an MCP tool was added or removed"
    );

    assert_eq!(
        variant_types(&schema_named("ws-client-envelope.json")),
        strings(&baseline, "client_messages"),
        "a client message type changed"
    );
    assert_eq!(
        variant_types(&schema_named("ws-server-envelope.json")),
        strings(&baseline, "server_messages"),
        "a server message type changed"
    );
    assert_eq!(
        enum_constants(&schema_named("run-inbox-item.json"), "InboxKind"),
        strings(&baseline, "inbox_kinds"),
        "an inbox item kind changed"
    );
    assert_eq!(
        enum_constants(&schema_named("run-comment-event.json"), "CommentKind"),
        strings(&baseline, "comment_kinds"),
        "a comment event kind changed"
    );

    let codes: Vec<u64> = (1000..5000_u16)
        .filter(|code| hex::console::proto::CloseCode::from_code(*code).is_some())
        .map(u64::from)
        .collect();
    let expected: Vec<u64> = baseline
        .get("close_codes")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("the baseline has no close_codes"))
        .iter()
        .filter_map(Value::as_u64)
        .collect();
    assert_eq!(codes, expected, "a close code was added or removed");
}

/// Every object schema's `required` list, keyed by its place in the file.
fn required_lists(node: &Value, pointer: &str, out: &mut Vec<(String, Vec<String>)>) {
    match node {
        Value::Object(map) => {
            if let Some(list) = map.get("required").and_then(Value::as_array) {
                let mut names: Vec<String> = list
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_owned))
                    .collect();
                names.sort();
                out.push((pointer.to_owned(), names));
            }
            for (key, value) in map {
                required_lists(value, &format!("{pointer}/{key}"), out);
            }
        }
        Value::Array(items) => {
            for (index, value) in items.iter().enumerate() {
                required_lists(value, &format!("{pointer}/{index}"), out);
            }
        }
        _ => {}
    }
}

/// C-3037: a field T10 adds (`rule` and `severity` on a finding, the queue's
/// `source`, `source_rev` and `value`) is optional, so no schema's `required`
/// list holds a name it did not hold before T10 and `schema_version` stays 1.
#[test]
fn every_new_field_is_optional() {
    let baseline = wire_baseline();
    let before = baseline
        .get("required")
        .and_then(Value::as_object)
        .unwrap_or_else(|| panic!("the baseline has no required map"));
    for entry in schemas::all() {
        let mut now = Vec::new();
        required_lists(&entry.schema, "", &mut now);
        for (pointer, names) in now {
            let Some(old) = before
                .get(&format!("{}#{pointer}", entry.file))
                .and_then(Value::as_array)
            else {
                continue;
            };
            for name in &names {
                assert!(
                    old.iter().any(|item| item.as_str() == Some(name)),
                    "{}{pointer}: `{name}` is newly required; a new field must be optional",
                    entry.file
                );
            }
        }
    }
    let finding = schema_named("tool-hex_record_check-output.json");
    let required = finding
        .pointer("/$defs/Finding/required")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("Finding lists its required fields"));
    for field in ["rule", "severity"] {
        assert!(
            finding
                .pointer(&format!("/$defs/Finding/properties/{field}"))
                .is_some(),
            "Finding has no `{field}`"
        );
        assert!(
            !required.iter().any(|item| item.as_str() == Some(field)),
            "`{field}` is required"
        );
    }
    assert_eq!(
        finding.get(VERSION_KEY).and_then(Value::as_u64),
        Some(1),
        "the finding fields are additive: schema_version stays 1"
    );
}

#[test]
fn nullable_output_fields_are_required() {
    let link = schemas::all()
        .into_iter()
        .find(|entry| entry.file == "tool-hex_console_link-output.json")
        .unwrap_or_else(|| panic!("the link output schema exists"));
    let required = link
        .schema
        .get("required")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("the schema lists required fields"));
    for field in [
        "schema_version",
        "url",
        "first_hop_url",
        "anchor",
        "anchor_state",
    ] {
        assert!(
            required.iter().any(|item| item.as_str() == Some(field)),
            "{field} is not required"
        );
    }
}
