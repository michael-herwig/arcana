//! `record --log <file>`: a command hook that logs its stdin and prints nothing.

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};

use super::spool::unix_ms;

/// Appends `{"recv_unix_ms", "input"}` for the payload on `input` as one line.
/// A payload that is not JSON is kept as a string.
pub(crate) fn record(mut input: impl Read, log: &Path) -> std::io::Result<()> {
    let mut text = String::new();
    input.read_to_string(&mut text)?;
    let received = unix_ms();
    let payload = serde_json::from_str::<Value>(&text).unwrap_or(Value::String(text));
    let mut line = json!({"recv_unix_ms": received, "input": payload}).to_string();
    line.push('\n');
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)?
        .write_all(line.as_bytes())
}

/// Exit 0 whatever happens: a hook failure must never reach the client.
pub(crate) fn run(args: &[String]) -> ExitCode {
    let Some(log) = super::flag(args, "--log") else {
        return super::usage(
            "record needs --log <file>",
            "run `probe-server record --log <file>`",
        );
    };
    if let Err(error) = record(std::io::stdin().lock(), Path::new(log)) {
        eprintln!("probe-server record: {error}");
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_one_line_per_payload_over_a_pipe() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("hooks.jsonl");
        for payload in [
            r#"{"hook_event_name":"Stop","session_id":"s1"}"#,
            "not json",
        ] {
            let (reader, mut writer) = std::io::pipe().unwrap();
            writer.write_all(payload.as_bytes()).unwrap();
            drop(writer);
            record(reader, &log).unwrap();
        }
        let lines: Vec<Value> = std::fs::read_to_string(&log)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["input"]["hook_event_name"], "Stop");
        assert_eq!(lines[1]["input"], "not json");
        assert!(lines[0]["recv_unix_ms"].as_u64().unwrap() > 0);
    }
}
