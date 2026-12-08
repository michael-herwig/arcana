//! The Preferences key `one-way-doors` at config vocabulary 7, read through
//! `hex config resolve` and `hex config check`.

use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

/// Runs `hex --root <root> config <args>`; its exit code and stdout.
fn hex(root: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("--root")
        .arg(root)
        .arg("config")
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("the hex binary starts: {error}"));
    let stdout =
        String::from_utf8(out.stdout).unwrap_or_else(|error| panic!("stdout is UTF-8: {error}"));
    (out.status.code().unwrap_or(-1), stdout)
}

fn answer(root: &Path, args: &[&str]) -> (i32, Value) {
    let (code, stdout) = hex(root, args);
    let value = serde_json::from_str(&stdout)
        .unwrap_or_else(|error| panic!("stdout is JSON ({error}): {stdout}"));
    (code, value)
}

/// A project whose `hex.md` Preferences block is `yaml`.
fn project(yaml: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir()
        .unwrap_or_else(|error| panic!("a temporary directory is created: {error}"));
    let memory = dir.path().join(".agents/memory/hex.md");
    let text = format!("# hex\n\n## Preferences\n\n```yaml\n{yaml}\n```\n");
    std::fs::create_dir_all(dir.path().join(".agents/memory"))
        .and_then(|()| std::fs::write(memory, text))
        .unwrap_or_else(|error| panic!("hex.md is written: {error}"));
    dir
}

#[test]
fn resolve_reports_the_vocabulary_reader_as_7() {
    let dir = project("limits:\n  loop-rounds: 1");
    let (code, got) = answer(dir.path(), &["resolve", "--json"]);
    assert_eq!(code, 0);
    assert_eq!(got["vocabulary"]["reader"], json!(7));
    let (_, text) = hex(dir.path(), &["resolve"]);
    assert!(text.contains("reader v7)"), "{text}");
}

#[test]
fn resolve_reads_the_globs_with_their_line() {
    let dir = project("one-way-doors:\n  - api/**\n  - 'schemas/*.json'");
    let (code, got) = answer(dir.path(), &["resolve", "--json"]);
    assert_eq!(code, 0);
    let entry = &got["values"]["one-way-doors"];
    assert_eq!(entry["value"], json!(["api/**", "schemas/*.json"]));
    assert_eq!(entry["source"], json!("block"));
    assert_eq!(got["warnings"], json!([]));
}

#[test]
fn an_absent_key_adds_no_value() {
    let dir = project("limits:\n  loop-rounds: 1");
    let (_, got) = answer(dir.path(), &["resolve", "--json"]);
    assert!(got["values"].get("one-way-doors").is_none());
}

#[test]
fn check_accepts_well_formed_globs() {
    let dir = project("one-way-doors:\n  - api/**\n  - src/*/public.rs");
    let (code, got) = answer(dir.path(), &["check", "--json"]);
    assert_eq!(code, 0);
    assert_eq!(got["counts"], json!({"errors": 0, "warnings": 0}));
}

#[test]
fn check_fails_on_each_malformed_glob() {
    let dir = project("one-way-doors:\n  - api/**\n  - ../escape\n  - a**b\n  - ''");
    let (code, got) = answer(dir.path(), &["check", "--json"]);
    assert_eq!(code, 1);
    let errors = got["errors"].as_array().expect("errors");
    assert_eq!(errors.len(), 3, "{errors:?}");
    for error in errors {
        assert_eq!(error["check"], json!("config-value"));
        assert_eq!(error["key"], json!("one-way-doors"));
    }
    assert!(
        errors[0]["message"]
            .as_str()
            .is_some_and(|m| m.contains("'../escape'"))
    );
    let (_, resolved) = answer(dir.path(), &["resolve", "--json"]);
    assert!(resolved["values"].get("one-way-doors").is_none());
}

#[test]
fn a_scalar_or_a_map_is_an_error() {
    for yaml in ["one-way-doors: api/**", "one-way-doors:\n  a: 1"] {
        let dir = project(yaml);
        let (code, got) = answer(dir.path(), &["check", "--json"]);
        assert_eq!(code, 1, "{yaml}");
        assert_eq!(got["errors"][0]["key"], json!("one-way-doors"), "{yaml}");
    }
}

#[test]
fn the_other_top_level_keys_still_list_the_shipped_set() {
    let dir = project("one-way-door:\n  - api/**");
    let (code, got) = answer(dir.path(), &["check", "--json"]);
    assert_eq!(code, 1);
    let message = got["errors"][0]["message"].as_str().expect("message");
    assert!(
        message.contains("Valid top-level keys: models, adversary,"),
        "{message}"
    );
}
