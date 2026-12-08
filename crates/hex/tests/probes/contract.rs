//! Contract tests of the probe harness: the result file and its schema, the
//! idle-rung choice, the decision thresholds of every probe and the live
//! opt-in. None is ignored, so CI runs them.

use std::fs;

use regex::Regex;
use serde_json::{Value, json};

use super::result::{
    CANDIDATES, Candidate, Cost, HOOK_EVENTS, IdleProbe, Method, NOTES_LIMIT, ProbeResult,
    WriteError, chosen, percentile, percentiles, write_result,
};
use super::{idle, live, p5, p6, p7, p9, p10};

const PROBE_RESULT_SCHEMA: &str = include_str!("../../schemas/probe-result.v1.json");
const IDLE_PROBE_SCHEMA: &str = include_str!("../../schemas/idle-probe.v1.json");

// ---- a small JSON Schema check: only the keywords the two schemas use ----

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|error| panic!("valid JSON: {error}"))
}

fn type_matches(name: &str, value: &Value) -> bool {
    match name {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "string" => value.is_string(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        "number" => value.is_number(),
        "integer" => value.is_i64() || value.is_u64(),
        _ => false,
    }
}

/// Collect every way `value` breaks `schema`: type, const, enum, pattern,
/// length and minimum, required and unknown keys, `$ref` into `$defs`, and
/// the order of keys against `properties`.
fn violations(root: &Value, schema: &Value, value: &Value, at: &str, out: &mut Vec<String>) {
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        match reference.strip_prefix('#').and_then(|p| root.pointer(p)) {
            Some(target) => violations(root, target, value, at, out),
            None => out.push(format!("{at}: unresolved $ref {reference}")),
        }
        return;
    }
    if schema.get("const").is_some_and(|c| c != value) {
        out.push(format!("{at}: not the const"));
    }
    if schema
        .get("enum")
        .and_then(Value::as_array)
        .is_some_and(|e| !e.contains(value))
    {
        out.push(format!("{at}: not in the enum"));
    }
    let types: Vec<&str> = match schema.get("type") {
        Some(Value::String(name)) => vec![name.as_str()],
        Some(Value::Array(names)) => names.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    if !types.is_empty() && !types.iter().any(|name| type_matches(name, value)) {
        out.push(format!("{at}: not of type {types:?}"));
    }
    if let Some(text) = value.as_str() {
        if let Some(pattern) = schema.get("pattern").and_then(Value::as_str) {
            let regex = Regex::new(pattern).unwrap_or_else(|error| panic!("pattern: {error}"));
            if !regex.is_match(text) {
                out.push(format!("{at}: does not match {pattern}"));
            }
        }
        let limit = schema.get("maxLength").and_then(Value::as_u64);
        if limit.is_some_and(|max| text.chars().count() as u64 > max) {
            out.push(format!("{at}: longer than maxLength"));
        }
    }
    if let (Some(number), Some(min)) = (
        value.as_f64(),
        schema.get("minimum").and_then(Value::as_f64),
    ) && number < min
    {
        out.push(format!("{at}: below minimum"));
    }
    if let (Some(items), Some(item_schema)) = (value.as_array(), schema.get("items")) {
        for (index, item) in items.iter().enumerate() {
            violations(root, item_schema, item, &format!("{at}[{index}]"), out);
        }
    }
    if let Some(object) = value.as_object() {
        object_violations(root, schema, object, at, out);
    }
}

fn object_violations(
    root: &Value,
    schema: &Value,
    object: &serde_json::Map<String, Value>,
    at: &str,
    out: &mut Vec<String>,
) {
    let declared: Vec<&String> = schema
        .get("properties")
        .and_then(Value::as_object)
        .map_or_default(|properties| properties.keys().collect());
    for key in schema
        .get("required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if key.as_str().is_some_and(|key| !object.contains_key(key)) {
            out.push(format!("{at}: missing required key {key}"));
        }
    }
    let closed = schema.get("additionalProperties") == Some(&Value::Bool(false));
    let mut last_position = None;
    for (key, child) in object {
        match declared.iter().position(|name| *name == key) {
            Some(position) => {
                if last_position.is_some_and(|last| position < last) {
                    out.push(format!("{at}: key {key} is out of the declared order"));
                }
                last_position = Some(position);
                if let Some(child_schema) = schema.pointer(&format!("/properties/{key}")) {
                    violations(root, child_schema, child, &format!("{at}/{key}"), out);
                }
            }
            None if closed => out.push(format!("{at}: unknown key {key}")),
            None => {}
        }
    }
}

fn check(schema_text: &str, value: &Value) -> Vec<String> {
    let schema = parse(schema_text);
    let mut out = Vec::new();
    violations(&schema, &schema, value, "", &mut out);
    out
}

fn example(schema_text: &str) -> Value {
    parse(schema_text)
        .get("examples")
        .and_then(|examples| examples.get(0))
        .cloned()
        .unwrap_or_else(|| panic!("the schema carries an example"))
}

fn keys(value: &Value) -> Vec<String> {
    value
        .as_object()
        .map_or_default(|o| o.keys().cloned().collect())
}

// ---- builders ----

fn sample_result(probe: &str) -> ProbeResult {
    ProbeResult {
        schema_version: 1,
        probe: probe.to_owned(),
        question: "Is the command path under p95 60 ms?".to_owned(),
        client: "claude-code".to_owned(),
        client_version: "2.1.337".to_owned(),
        platform: "linux-x86_64".to_owned(),
        run_at: "2026-12-05T12:00:00Z".to_owned(),
        method: Method::Composition,
        runs: 1000,
        observations: json!({"calls": 1000, "path": "composition"}),
        pass: true,
        decision: "ocx_launch".to_owned(),
        estimate: true,
        unverified_platforms: vec!["macos".to_owned(), "windows".to_owned()],
        cost: Cost {
            sessions: 0,
            usd_cap: 0.0,
            wall_s: 42,
        },
        notes: "Measured by composition.".to_owned(),
    }
}

fn candidate(name: &str, pass: bool) -> Candidate {
    Candidate {
        name: name.to_owned(),
        pass,
        runs: 10,
        wakes: if pass { 10 } else { 3 },
        latency_ms_p95: pass.then_some(1800.0),
        notes: String::new(),
    }
}

fn tempdir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap_or_else(|error| panic!("a temporary directory: {error}"))
}

fn names_in(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("the directory lists: {error}"))
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

// ---- the result file ----

#[test]
fn c001_result_round_trips_through_json() {
    let result = sample_result("P-9");
    let text = serde_json::to_string(&result).unwrap_or_else(|error| panic!("encodes: {error}"));
    let back: ProbeResult =
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("decodes: {error}"));
    assert_eq!(back, result);
}

#[test]
fn c001_result_keys_follow_the_declared_order() {
    let value =
        serde_json::to_value(sample_result("P-9")).unwrap_or_else(|error| panic!("{error}"));
    let declared = keys(
        parse(PROBE_RESULT_SCHEMA)
            .get("properties")
            .unwrap_or(&Value::Null),
    );
    assert_eq!(keys(&value), declared);
    assert_eq!(declared.first().map(String::as_str), Some("schema_version"));
    assert_eq!(declared.last().map(String::as_str), Some("notes"));
}

#[test]
fn c001_serialised_result_validates_against_its_schema() {
    let value =
        serde_json::to_value(sample_result("P-5")).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(check(PROBE_RESULT_SCHEMA, &value), Vec::<String>::new());
}

#[test]
fn c001_schema_accepts_its_example_in_declared_order() {
    assert_eq!(
        check(PROBE_RESULT_SCHEMA, &example(PROBE_RESULT_SCHEMA)),
        Vec::<String>::new()
    );
}

#[test]
fn c001_schema_rejects_a_missing_key() {
    let mut value = example(PROBE_RESULT_SCHEMA);
    value.as_object_mut().map(|o| o.shift_remove("estimate"));
    assert!(
        check(PROBE_RESULT_SCHEMA, &value)
            .iter()
            .any(|v| v.contains("missing required key"))
    );
}

#[test]
fn c001_schema_rejects_keys_out_of_order() {
    let mut value = example(PROBE_RESULT_SCHEMA);
    let moved = value.as_object_mut().and_then(|o| o.shift_remove("probe"));
    value
        .as_object_mut()
        .map(|o| o.insert("probe".to_owned(), moved.unwrap_or_default()));
    assert!(
        check(PROBE_RESULT_SCHEMA, &value)
            .iter()
            .any(|v| v.contains("out of the declared order"))
    );
}

#[test]
fn c001_schema_rejects_an_unknown_key_and_a_wrong_type() {
    let mut value = example(PROBE_RESULT_SCHEMA);
    value
        .as_object_mut()
        .map(|o| o.insert("extra".to_owned(), json!(1)));
    value["pass"] = json!("yes");
    let found = check(PROBE_RESULT_SCHEMA, &value);
    assert!(
        found.iter().any(|v| v.contains("unknown key extra")),
        "{found:?}"
    );
    assert!(
        found.iter().any(|v| v.contains("/pass: not of type")),
        "{found:?}"
    );
}

#[test]
fn c001_writer_names_the_file_after_the_probe() {
    let dir = tempdir();
    let path =
        write_result(dir.path(), &sample_result("P-10")).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(path, dir.path().join("p-10.json"));
    let text = fs::read_to_string(&path).unwrap_or_default();
    assert!(text.ends_with("}\n"));
    assert_eq!(
        check(PROBE_RESULT_SCHEMA, &parse(&text)),
        Vec::<String>::new()
    );
}

#[test]
fn c001_writer_refuses_a_probe_id_that_names_no_result_file() {
    let dir = tempdir();
    for probe in [
        "", "P-", "p-7", "P-7a", "P-7.json", "P-7/../x", "../P-7", "P--1", "Q-1",
    ] {
        let error = write_result(dir.path(), &sample_result(probe)).err();
        assert!(
            matches!(error, Some(WriteError::BadProbe(_))),
            "{probe:?}: {error:?}"
        );
    }
    assert_eq!(names_in(dir.path()), Vec::<String>::new());
}

#[test]
fn c001_writer_refuses_notes_over_the_limit_and_keeps_the_previous_file() {
    let dir = tempdir();
    let mut result = sample_result("P-7");
    write_result(dir.path(), &result).unwrap_or_else(|error| panic!("{error}"));
    let before = fs::read_to_string(dir.path().join("p-7.json")).unwrap_or_default();

    result.notes = "x".repeat(NOTES_LIMIT + 1);
    result.pass = false;
    let error = write_result(dir.path(), &result).err();
    assert!(
        matches!(error, Some(WriteError::NotesTooLong(n)) if n == NOTES_LIMIT + 1),
        "{error:?}"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("p-7.json")).unwrap_or_default(),
        before
    );

    result.notes = "x".repeat(NOTES_LIMIT);
    assert!(write_result(dir.path(), &result).is_ok());
}

#[test]
fn c001_writer_replaces_the_file_and_leaves_no_temp_file() {
    let dir = tempdir();
    let mut result = sample_result("P-7");
    write_result(dir.path(), &result).unwrap_or_else(|error| panic!("{error}"));
    result.pass = false;
    result.run_at = "2026-12-06T08:00:00Z".to_owned();
    write_result(dir.path(), &result).unwrap_or_else(|error| panic!("{error}"));

    assert_eq!(names_in(dir.path()), vec!["p-7.json".to_owned()]);
    let back: ProbeResult =
        serde_json::from_str(&fs::read_to_string(dir.path().join("p-7.json")).unwrap_or_default())
            .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(back, result);
}

#[test]
fn c001_writer_failure_leaves_no_temp_file() {
    let dir = tempdir();
    fs::create_dir(dir.path().join("p-7.json")).unwrap_or_else(|error| panic!("{error}"));
    let error = write_result(dir.path(), &sample_result("P-7")).err();
    assert!(matches!(error, Some(WriteError::Io { .. })), "{error:?}");
    assert_eq!(names_in(dir.path()), vec!["p-7.json".to_owned()]);
}

// ---- percentiles ----

#[test]
fn nearest_rank_percentiles_of_one_to_one_hundred() {
    let values: Vec<f64> = (1..=100).map(f64::from).collect();
    let found = percentiles(&values).unwrap_or_else(|| panic!("a sample"));
    assert_eq!((found.p50, found.p95, found.p99), (50.0, 95.0, 99.0));
}

#[test]
fn nearest_rank_rounds_up_and_ignores_input_order() {
    assert_eq!(percentile(&[5.0, 1.0, 3.0], 50), Some(3.0));
    assert_eq!(percentile(&[9.0], 99), Some(9.0));
    let twenty: Vec<f64> = (1..=20).rev().map(f64::from).collect();
    assert_eq!(percentile(&twenty, 95), Some(19.0));
    assert_eq!(percentile(&[], 95), None);
    assert_eq!(percentiles(&[]), None);
}

// ---- the idle result and `chosen` ----

#[test]
fn c002_schema_accepts_its_example_in_declared_order() {
    assert_eq!(
        check(IDLE_PROBE_SCHEMA, &example(IDLE_PROBE_SCHEMA)),
        Vec::<String>::new()
    );
}

#[test]
fn c002_schema_rejects_a_missing_candidate_and_an_unknown_choice() {
    let mut value = example(IDLE_PROBE_SCHEMA);
    value["candidates"]
        .as_object_mut()
        .map(|o| o.shift_remove("channel"));
    value["chosen"] = json!("socket");
    let found = check(IDLE_PROBE_SCHEMA, &value);
    assert!(
        found.iter().any(|v| v.contains("missing required key")),
        "{found:?}"
    );
    assert!(
        found.iter().any(|v| v.contains("/chosen: not in the enum")),
        "{found:?}"
    );
}

#[test]
fn c002_serialised_idle_probe_validates_even_with_a_missing_candidate() {
    let probe = IdleProbe::new(
        "2.1.337".to_owned(),
        "linux-x86_64".to_owned(),
        "2026-12-05T12:00:00Z".to_owned(),
        vec![candidate("wait_call", true)],
    );
    let value = serde_json::to_value(&probe).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(check(IDLE_PROBE_SCHEMA, &value), Vec::<String>::new());
    assert_eq!(
        keys(&value["candidates"]),
        CANDIDATES.map(str::to_owned).to_vec()
    );
    assert_eq!(value["candidates"]["asyncRewake"]["pass"], json!(false));
    assert_eq!(value["chosen"], json!("wait_call"));
}

#[test]
fn c002_chosen_over_all_sixteen_pass_combinations() {
    for mask in 0_u8..16 {
        let candidates: Vec<Candidate> = CANDIDATES
            .iter()
            .enumerate()
            .map(|(bit, name)| candidate(name, mask & (1 << bit) != 0))
            .collect();
        let expected = if mask & 1 != 0 {
            "asyncRewake"
        } else if mask & 2 != 0 {
            "wait_call"
        } else {
            "none"
        };
        assert_eq!(chosen(&candidates), expected, "mask {mask:04b}");
    }
}

#[test]
fn c002_a_missing_candidate_counts_as_not_passed() {
    assert_eq!(chosen(&[]), "none");
    assert_eq!(chosen(&[candidate("wait_call", true)]), "wait_call");
    assert_eq!(
        chosen(&[
            candidate("asyncRewake", false),
            candidate("wait_call", true)
        ]),
        "wait_call"
    );
    assert_eq!(
        chosen(&[candidate("socket", true), candidate("channel", true)]),
        "none"
    );
    assert_eq!(
        chosen(&[candidate("socket", true), candidate("asyncRewake", true)]),
        "asyncRewake"
    );
}

// ---- the live opt-in ----

#[test]
fn a_live_probe_without_the_opt_in_fails_with_how_to_opt_in() {
    // `/tmp/s` is not absolute on Windows (no drive).
    let abs = std::env::temp_dir().join("s").display().to_string();
    let abs = abs.as_str();
    for (live_flag, scratch) in [
        (None, Some(abs)),
        (Some("0"), Some(abs)),
        (Some("1"), None),
        (Some("1"), Some("relative/dir")),
    ] {
        let message = live::opt_in_from(live_flag, scratch)
            .err()
            .unwrap_or_default();
        assert!(message.contains("HEX_PROBE_LIVE=1"), "{message}");
        assert!(message.contains("HEX_PROBE_SCRATCH"), "{message}");
    }
    assert_eq!(live::opt_in_from(Some("1"), Some(abs)), Ok(abs.into()));
}

// ---- decision rule: P-7 ----

fn p7_base() -> p7::Observations {
    let mut entries: Vec<p7::Entry> = HOOK_EVENTS
        .iter()
        .map(|event| p7::Entry {
            event: (*event).to_owned(),
            rendered: true,
            fired: p7::MUST_FIRE.contains(event),
        })
        .collect();
    entries.push(p7::Entry {
        event: "SessionStart:clear".to_owned(),
        rendered: true,
        fired: false,
    });
    entries.push(p7::Entry {
        event: "SessionStart:compact".to_owned(),
        rendered: true,
        fired: false,
    });
    p7::Observations {
        build_ok: true,
        install_ok: true,
        entries,
        async_rewake_rendered: true,
    }
}

#[test]
fn c003_p7_picks_mcp_tool_when_everything_renders_and_the_triggerable_entries_fire() {
    assert_eq!(p7::decide(&p7_base()), p7::Decision::McpTool);
    assert_eq!(p7::decide(&p7_base()).as_str(), "mcp_tool");
}

#[test]
fn c003_p7_falls_back_to_command_on_each_single_failure() {
    let decide_with = |mutate: &dyn Fn(&mut p7::Observations)| {
        let mut observations = p7_base();
        mutate(&mut observations);
        p7::decide(&observations)
    };
    let unrender = |event: &'static str| {
        move |o: &mut p7::Observations| {
            o.entries
                .iter_mut()
                .filter(|e| e.event == event)
                .for_each(|e| e.rendered = false);
        }
    };
    let command = p7::Decision::Command;
    assert_eq!(decide_with(&|o| o.build_ok = false), command, "build");
    assert_eq!(decide_with(&|o| o.install_ok = false), command, "install");
    assert_eq!(
        decide_with(&|o| o.async_rewake_rendered = false),
        command,
        "asyncRewake"
    );
    assert_eq!(
        decide_with(&|o| o.entries.retain(|e| e.event != "PostToolBatch")),
        command,
        "missing event"
    );
    assert_eq!(
        decide_with(&unrender("Notification")),
        command,
        "Notification not rendered"
    );
    assert_eq!(
        decide_with(&unrender("SessionStart:clear")),
        command,
        "clear not rendered"
    );
    for event in p7::MUST_FIRE {
        let mut observations = p7_base();
        observations
            .entries
            .iter_mut()
            .filter(|e| e.event == event)
            .for_each(|e| e.fired = false);
        assert_eq!(
            p7::decide(&observations),
            p7::Decision::Command,
            "{event} did not fire"
        );
    }
}

#[test]
fn c003_p7_asks_only_that_notification_and_session_start_variants_render() {
    let mut observations = p7_base();
    observations.entries.iter_mut().for_each(|e| {
        if !p7::MUST_FIRE.contains(&e.event.as_str()) {
            e.fired = false;
        }
    });
    assert_eq!(p7::decide(&observations), p7::Decision::McpTool);
}

// ---- decision rule: P-5 ----

fn p5_base() -> p5::Observations {
    let events = HOOK_EVENTS
        .iter()
        .map(|event| {
            let count = if matches!(*event, "PreToolUse" | "PostToolUse") {
                20
            } else {
                1
            };
            p5::EventCount {
                event: (*event).to_owned(),
                fired: count,
                arrived: count,
                empty_paths_ok: true,
            }
        })
        .collect();
    p5::Observations {
        events,
        launch_session_start_arrived: false,
        unlisted_callable: true,
        latency_ms: vec![10.0; 100],
    }
}

fn p5_with(event: &str, fired: u32, arrived: u32) -> p5::Observations {
    let mut observations = p5_base();
    observations
        .events
        .iter_mut()
        .filter(|e| e.event == event)
        .for_each(|e| (e.fired, e.arrived) = (fired, arrived));
    observations
}

#[test]
fn c003_p5_picks_mcp_tool_on_a_clean_run() {
    assert_eq!(p5::decide(&p5_base()), p5::Decision::McpTool);
}

#[test]
fn c003_p5_needs_twenty_of_twenty_for_the_tool_events() {
    for event in ["PreToolUse", "PostToolUse"] {
        assert_eq!(
            p5::decide(&p5_with(event, 20, 20)),
            p5::Decision::McpTool,
            "{event} 20/20"
        );
        assert_eq!(
            p5::decide(&p5_with(event, 21, 21)),
            p5::Decision::McpTool,
            "{event} 21/21"
        );
        assert_eq!(
            p5::decide(&p5_with(event, 20, 19)),
            p5::Decision::Command,
            "{event} 19 of 20"
        );
        assert_eq!(
            p5::decide(&p5_with(event, 19, 19)),
            p5::Decision::Command,
            "{event} only 19 fired"
        );
        assert_eq!(
            p5::decide(&p5_with(event, 20, 21)),
            p5::Decision::Command,
            "{event} 21 arrived"
        );
    }
}

#[test]
fn c003_p5_needs_every_other_event_to_arrive_exactly_as_often_as_it_fired() {
    for event in HOOK_EVENTS
        .iter()
        .filter(|e| !matches!(**e, "PreToolUse" | "PostToolUse"))
    {
        assert_eq!(
            p5::decide(&p5_with(event, 3, 3)),
            p5::Decision::McpTool,
            "{event} 3/3"
        );
        assert_eq!(
            p5::decide(&p5_with(event, 1, 0)),
            p5::Decision::Command,
            "{event} lost"
        );
        assert_eq!(
            p5::decide(&p5_with(event, 1, 2)),
            p5::Decision::Command,
            "{event} doubled"
        );
        assert_eq!(
            p5::decide(&p5_with(event, 0, 0)),
            p5::Decision::Command,
            "{event} never fired"
        );
    }
}

#[test]
fn c003_p5_fails_on_a_missing_event_an_empty_path_miss_or_a_launch_arrival() {
    let mut missing = p5_base();
    missing.events.retain(|e| e.event != "SubagentStop");
    assert_eq!(p5::decide(&missing), p5::Decision::Command);

    let mut paths = p5_base();
    paths
        .events
        .iter_mut()
        .filter(|e| e.event == "PreToolUse")
        .for_each(|e| e.empty_paths_ok = false);
    assert_eq!(p5::decide(&paths), p5::Decision::Command);

    let mut launch = p5_base();
    launch.launch_session_start_arrived = true;
    assert_eq!(p5::decide(&launch), p5::Decision::Command);
}

#[test]
fn c003_p5_latency_p95_is_thirty_milliseconds_at_most() {
    let with = |latency_ms: Vec<f64>| p5::Observations {
        latency_ms,
        ..p5_base()
    };
    assert_eq!(
        p5::decide(&with(vec![30.0; 100])),
        p5::Decision::McpTool,
        "p95 30 ms"
    );
    assert_eq!(
        p5::decide(&with(vec![31.0; 100])),
        p5::Decision::Command,
        "p95 31 ms"
    );
    let tail = |slow: usize| {
        let mut values = vec![1.0; 100 - slow];
        values.extend(vec![500.0; slow]);
        with(values)
    };
    assert_eq!(
        p5::decide(&tail(5)),
        p5::Decision::McpTool,
        "5 slow of 100 sit above p95"
    );
    assert_eq!(
        p5::decide(&tail(6)),
        p5::Decision::Command,
        "6 slow of 100 reach p95"
    );
    assert_eq!(
        p5::decide(&with(Vec::new())),
        p5::Decision::Command,
        "no latency measured"
    );
}

#[test]
fn c003_p5_records_that_listing_is_required_when_the_unlisted_tool_failed() {
    assert!(!p5_base().listing_required());
    assert!(
        p5::Observations {
            unlisted_callable: false,
            ..p5_base()
        }
        .listing_required()
    );
}

// ---- decision rule: P-6 ----

#[test]
fn c003_p6_chooses_attribution_from_the_agent_id_and_the_workflow() {
    let observations = |agent_id_equal, workflow_fires_hooks| p6::Observations {
        agent_id_equal,
        subagent_events_carry_agent_id: true,
        cwd_is_worktree: true,
        workflow_fires_hooks,
    };
    let label = |o| p6::decide(o).label();
    assert_eq!(
        label(observations(true, p6::WorkflowHooks::Fires)),
        "fifo_with_correction"
    );
    assert_eq!(
        label(observations(false, p6::WorkflowHooks::Fires)),
        "fifo_only"
    );
    assert_eq!(
        label(observations(true, p6::WorkflowHooks::Silent)),
        "fifo_with_correction+workflow_git_derived"
    );
    assert_eq!(
        label(observations(false, p6::WorkflowHooks::Unavailable)),
        "fifo_only+workflow_git_derived"
    );
}

#[test]
fn c003_p6_other_observations_are_recorded_not_decisive() {
    let o = p6::Observations {
        agent_id_equal: true,
        subagent_events_carry_agent_id: false,
        cwd_is_worktree: false,
        workflow_fires_hooks: p6::WorkflowHooks::Fires,
    };
    assert_eq!(p6::decide(o).label(), "fifo_with_correction");
}

// ---- decision rule: P-10 ----

fn p10_base() -> p10::Observations {
    p10::Observations {
        fixtures: 40,
        misses: Vec::new(),
        false_hits: Vec::new(),
        panics: 0,
        max_ms: 12.0,
    }
}

#[test]
fn c003_p10_picks_the_leaf_pass_on_a_clean_corpus() {
    assert_eq!(p10::decide(&p10_base()), p10::Decision::LeafPass);
    assert_eq!(p10::decide(&p10_base()).as_str(), "leaf_pass");
}

#[test]
fn c003_p10_falls_back_to_fenced_on_any_miss_false_hit_panic_or_empty_corpus() {
    let cases = [
        p10::Observations {
            misses: vec!["crlf".to_owned()],
            ..p10_base()
        },
        p10::Observations {
            false_hits: vec!["fenced-code".to_owned()],
            ..p10_base()
        },
        p10::Observations {
            panics: 1,
            ..p10_base()
        },
        p10::Observations {
            fixtures: 0,
            ..p10_base()
        },
    ];
    for observations in cases {
        assert_eq!(
            p10::decide(&observations),
            p10::Decision::Fenced,
            "{observations:?}"
        );
    }
    assert_eq!(p10::Decision::Fenced.as_str(), "fenced");
}

#[test]
fn c003_p10_the_slowest_hostile_case_may_take_five_hundred_milliseconds() {
    let at = |max_ms| {
        p10::decide(&p10::Observations {
            max_ms,
            ..p10_base()
        })
    };
    assert_eq!(at(500.0), p10::Decision::LeafPass);
    assert_eq!(at(500.1), p10::Decision::Fenced);
}

// ---- decision rule: P-9 ----

fn p9_with(latency: f64, slow: usize, calls: usize) -> p9::Observations {
    let mut latency_ms = vec![1.0; calls - slow];
    latency_ms.extend(vec![latency; slow]);
    p9::Observations { latency_ms }
}

#[test]
fn c003_p9_p95_is_sixty_milliseconds_at_most_over_a_thousand_calls() {
    assert_eq!(
        p9::decide(&p9_with(60.0, 1000, 1000)),
        p9::Decision::OcxLaunch,
        "60 ms"
    );
    assert_eq!(
        p9::decide(&p9_with(61.0, 1000, 1000)),
        p9::Decision::DirectBinary,
        "61 ms"
    );
    assert_eq!(
        p9::decide(&p9_with(500.0, 50, 1000)),
        p9::Decision::OcxLaunch,
        "50 slow of 1000"
    );
    assert_eq!(
        p9::decide(&p9_with(500.0, 51, 1000)),
        p9::Decision::DirectBinary,
        "51 slow of 1000"
    );
    assert_eq!(
        p9::decide(&p9_with(1.0, 0, 999)),
        p9::Decision::DirectBinary,
        "999 calls"
    );
    assert_eq!(p9::decide(&p9_with(1.0, 0, 1000)).as_str(), "ocx_launch");
    assert_eq!(p9::Decision::DirectBinary.as_str(), "direct_binary");
}

// ---- decision rule: P-1 to P-4 ----

fn length(idle_s: u32, latency: f64) -> idle::IdleLength {
    idle::IdleLength {
        idle_s,
        runs: 5,
        wakes: 5,
        latency_ms: vec![latency; 5],
        marker_counts: vec![1; 5],
        rearmed: vec![true; 5],
    }
}

fn p1_base() -> idle::P1Observations {
    idle::P1Observations {
        lengths: vec![length(30, 1000.0), length(300, 1000.0)],
        timeout_exit_code: Some(0),
        timeout_turn_started: false,
    }
}

fn p1_with(f: impl Fn(&mut idle::P1Observations)) -> idle::Decision {
    let mut observations = p1_base();
    f(&mut observations);
    idle::decide_p1(&observations)
}

#[test]
fn c003_p1_passes_on_five_of_five_wakes_at_both_lengths() {
    assert_eq!(idle::decide_p1(&p1_base()), idle::Decision::Pass);
    assert!(idle::decide_p1(&p1_base()).passed());
}

#[test]
fn c003_p1_four_of_five_wakes_at_either_length_fails() {
    for index in 0..2 {
        let decision = p1_with(|o| {
            o.lengths[index].wakes = 4;
            o.lengths[index].latency_ms.pop();
            o.lengths[index].marker_counts.pop();
        });
        assert_eq!(decision, idle::Decision::Fail, "length {index}");
    }
    assert_eq!(
        p1_with(|o| o.lengths[0].runs = 4),
        idle::Decision::Fail,
        "four runs of four"
    );
    assert_eq!(
        p1_with(|o| o.lengths.truncate(1)),
        idle::Decision::Fail,
        "no 300 s length"
    );
    assert_eq!(
        p1_with(|o| drop(o.lengths.remove(0))),
        idle::Decision::Fail,
        "no 30 s length"
    );
}

#[test]
fn c003_p1_the_marker_must_appear_exactly_once() {
    assert_eq!(
        p1_with(|o| o.lengths[1].marker_counts[2] = 2),
        idle::Decision::Fail,
        "twice"
    );
    assert_eq!(
        p1_with(|o| o.lengths[0].marker_counts[0] = 0),
        idle::Decision::Fail,
        "never"
    );
}

#[test]
fn c003_p1_pooled_wake_p95_is_five_seconds_at_most() {
    assert_eq!(
        p1_with(|o| o.lengths[1].latency_ms[0] = 5000.0),
        idle::Decision::Pass,
        "5000 ms"
    );
    assert_eq!(
        p1_with(|o| o.lengths[1].latency_ms = vec![5000.0; 5]),
        idle::Decision::Pass,
        "p95 5000 ms"
    );
    assert_eq!(
        p1_with(|o| o.lengths[1].latency_ms = vec![5001.0; 5]),
        idle::Decision::Fail,
        "p95 5001 ms"
    );
}

#[test]
fn c003_p1_the_sixty_second_waiter_exits_zero_and_starts_no_turn() {
    assert_eq!(
        p1_with(|o| o.timeout_exit_code = Some(2)),
        idle::Decision::Fail
    );
    assert_eq!(
        p1_with(|o| o.timeout_exit_code = None),
        idle::Decision::Fail
    );
    assert_eq!(
        p1_with(|o| o.timeout_turn_started = true),
        idle::Decision::Fail
    );
}

fn p2_with(f: impl Fn(&mut idle::P2Observations)) -> idle::Decision {
    let mut observations = idle::P2Observations {
        lengths: vec![length(30, 1000.0), length(300, 1000.0)],
    };
    f(&mut observations);
    idle::decide_p2(&observations)
}

#[test]
fn c003_p2_needs_five_of_five_wakes_and_re_arms_at_both_lengths() {
    assert_eq!(p2_with(|_| {}), idle::Decision::Pass);
    assert_eq!(
        p2_with(|o| o.lengths[0].wakes = 4),
        idle::Decision::Fail,
        "4 of 5 wakes"
    );
    assert_eq!(
        p2_with(|o| o.lengths[1].rearmed[3] = false),
        idle::Decision::Fail,
        "one run not re-armed"
    );
    assert_eq!(
        p2_with(|o| o.lengths[1].rearmed.truncate(4)),
        idle::Decision::Fail,
        "a run unaccounted"
    );
    assert_eq!(
        p2_with(|o| o.lengths.truncate(1)),
        idle::Decision::Fail,
        "no 300 s length"
    );
}

#[test]
fn c003_p2_latency_p95_is_five_seconds_at_most_and_the_marker_count_is_not_decisive() {
    assert_eq!(
        p2_with(|o| o.lengths[0].latency_ms = vec![5000.0; 5]),
        idle::Decision::Pass
    );
    assert_eq!(
        p2_with(|o| o.lengths[0].latency_ms = vec![5001.0; 5]),
        idle::Decision::Fail
    );
    assert_eq!(
        p2_with(|o| o.lengths[0].marker_counts = vec![2; 5]),
        idle::Decision::Pass
    );
}

#[test]
fn c003_p3_and_p4_need_the_flag_and_three_of_three_wakes() {
    let decide = |available, runs, wakes| {
        idle::decide_wakes(&idle::WakeObservations {
            available,
            runs,
            wakes,
        })
    };
    assert_eq!(decide(true, 3, 3), idle::Decision::Pass);
    assert_eq!(decide(true, 3, 2), idle::Decision::Fail, "2 of 3");
    assert_eq!(decide(true, 2, 2), idle::Decision::Fail, "2 of 2");
    assert_eq!(decide(false, 3, 3), idle::Decision::Fail, "flag absent");
    assert_eq!(decide(false, 0, 0), idle::Decision::Fail, "nothing run");
}

#[test]
fn committed_results_and_idle_probe_validate_against_their_schemas() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let idle: Value = serde_json::from_str(include_str!("../../data/idle-probe.json"))
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(check(IDLE_PROBE_SCHEMA, &idle), Vec::<String>::new());
    for entry in std::fs::read_dir(dir.join("tests/probes/results"))
        .unwrap_or_else(|error| panic!("{error}"))
    {
        let path = entry.unwrap_or_else(|error| panic!("{error}")).path();
        let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{error}"));
        let value: Value = serde_json::from_str(&text).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            check(PROBE_RESULT_SCHEMA, &value),
            Vec::<String>::new(),
            "{}",
            path.display()
        );
    }
}
