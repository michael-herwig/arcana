//! Replaying one transcript: paired tool-call totals per `<artifact>|<key>` and shape statistics.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use super::callkey::call_key;
use super::entry::{instant, name_ok};
use super::num::float;
use crate::py::{py_strip, re, universal_newlines};

const META_TYPES: [&str; 22] = [
    "summary",
    "system",
    "attachment",
    "file-history-snapshot",
    "file-history-delta",
    "mode",
    "permission-mode",
    "atis-latch",
    "bridge-session",
    "last-prompt",
    "ai-title",
    "custom-title",
    "agent-name",
    "queue-operation",
    "cost-state",
    "pr-link",
    "frame-link",
    "history-suppression",
    "fork-context-ref",
    "progress",
    "artifact-comment-monitor",
    "artifact-autoreact-ledger",
];
const BLOCK_TYPES: [&str; 9] = [
    "text",
    "thinking",
    "redacted_thinking",
    "tool_use",
    "tool_result",
    "image",
    "document",
    "server_tool_use",
    "web_search_tool_result",
];

static VERSION: LazyLock<Regex> = LazyLock::new(|| re(r"\A[0-9A-Za-z.+-]{1,32}\z"));

/// Paired-call totals of one key in one session.
#[derive(Debug, Clone, Copy)]
pub(super) struct Total {
    pub(super) ms: i64,
    pub(super) errors: i64,
    pub(super) ts: i64,
    pub(super) retries: i64,
}

/// What a replay found.
#[derive(Debug, Default, Clone)]
pub(super) struct Scan {
    pub(super) totals: BTreeMap<String, Total>,
    /// Records of a shape the miner does not know.
    pub(super) counted: u32,
    pub(super) pairs: u32,
    pub(super) versions: BTreeSet<String>,
    /// Moments of the records inside the repository.
    pub(super) ts: Vec<i64>,
    /// Each `Skill` call: its moment and the skill it names.
    pub(super) skills: Vec<(i64, String)>,
}

/// The records of a transcript; a line that is not JSON is `None`.
///
/// Reads like `open(encoding="utf-8", errors="replace")`: lossy UTF-8 and `\r`, `\r\n` or `\n`
/// ends a line. Only one raw line is held besides the records.
pub(super) fn read_records(path: &Path) -> std::io::Result<Vec<Option<Value>>> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut raw = Vec::new();
    let mut out = Vec::new();
    loop {
        raw.clear();
        if reader.read_until(b'\n', &mut raw)? == 0 {
            return Ok(out);
        }
        // A raw line ends at `\n`, so a `\r\n` pair never straddles two reads.
        let text = universal_newlines(&String::from_utf8_lossy(&raw));
        out.extend(
            text.split('\n')
                .filter(|line| !py_strip(line).is_empty())
                .map(|line| serde_json::from_str(line).ok()),
        );
    }
}

/// Python's `round(delta_us / 1e6 * 1000)`, never below zero.
fn busy_ms(from: i64, to: i64) -> i64 {
    let micros = float(to.saturating_sub(from));
    let ms = (micros / 1e6 * 1000.0).round_ties_even();
    format!("{ms:.0}").parse::<i64>().unwrap_or(0).max(0)
}

struct Scanner<'a> {
    roots: &'a [String],
    skill: String,
    uses: HashMap<String, (i64, Option<String>)>,
    failed: HashSet<String>,
    /// The latest call of an in-repo key: its id and key.
    prev: Option<(String, String)>,
    out: Scan,
}

/// Replays `records`; `skill` names the skill in force when the transcript starts.
pub(super) fn scan(records: &[Option<Value>], roots: &[String], skill: &str) -> Scan {
    let mut scanner = Scanner {
        roots,
        skill: skill.to_owned(),
        uses: HashMap::new(),
        failed: HashSet::new(),
        prev: None,
        out: Scan::default(),
    };
    for rec in records {
        match rec {
            Some(rec) => scanner.record(rec),
            None => scanner.out.counted += 1,
        }
    }
    scanner.out
}

fn known_block(block: &Value) -> bool {
    block
        .get("type")
        .and_then(Value::as_str)
        .is_some_and(|t| BLOCK_TYPES.contains(&t))
}

impl Scanner<'_> {
    fn record(&mut self, rec: &Value) {
        let Some(map) = rec.as_object() else {
            self.out.counted += 1;
            return;
        };
        let Some(typ) = map.get("type").and_then(Value::as_str) else {
            self.out.counted += 1;
            return;
        };
        if META_TYPES.contains(&typ) {
            return;
        }
        let Some(ts) = map.get("timestamp").and_then(instant) else {
            self.out.counted += 1;
            return;
        };
        let content = map
            .get("message")
            .and_then(Value::as_object)
            .and_then(|m| m.get("content"));
        if !matches!(typ, "user" | "assistant") || content.is_some_and(Value::is_string) {
            return;
        }
        if let Some(version) = map.get("version").and_then(Value::as_str)
            && VERSION.is_match(version)
        {
            self.out.versions.insert(version.to_owned());
        }
        let in_scope = map
            .get("cwd")
            .and_then(Value::as_str)
            .is_some_and(|cwd| self.roots.iter().any(|r| in_root(cwd, r)));
        if in_scope {
            self.out.ts.push(ts);
        }
        let blocks: &[Value] = content
            .and_then(Value::as_array)
            .map_or_else(<&[Value]>::default, Vec::as_slice);
        let unknown = match content {
            Some(Value::Array(items)) => items.iter().any(|b| !known_block(b)),
            _ => true,
        };
        if unknown {
            self.out.counted += 1;
        }
        for block in blocks.iter().filter_map(Value::as_object) {
            self.block(block, typ, ts, in_scope);
        }
    }

    fn block(&mut self, block: &Map<String, Value>, typ: &str, ts: i64, in_scope: bool) {
        let kind = block.get("type").and_then(Value::as_str);
        match (kind, typ) {
            (Some("tool_use"), "assistant") => {
                if let Some(id) = block.get("id").and_then(Value::as_str) {
                    self.tool_use(block, id, ts, in_scope);
                }
            }
            (Some("tool_result"), "user") => {
                if let Some(id) = block.get("tool_use_id").and_then(Value::as_str) {
                    self.tool_result(block, id, ts);
                }
            }
            _ => {}
        }
    }

    fn tool_use(&mut self, block: &Map<String, Value>, id: &str, ts: i64, in_scope: bool) {
        let input = block.get("input");
        let key = in_scope.then(|| {
            format!(
                "{}|{}",
                self.skill,
                call_key(block.get("name"), block.get("input"))
            )
        });
        self.uses.insert(id.to_owned(), (ts, key.clone()));
        if let Some(key) = key {
            let retried = self.prev.as_ref().is_some_and(|(prev_id, prev_key)| {
                *prev_key == key && self.failed.contains(prev_id)
            });
            if retried {
                self.total(&key, ts).retries += 1;
            }
            self.prev = Some((id.to_owned(), key));
        }
        let named = input
            .and_then(|i| i.get("skill"))
            .and_then(Value::as_str)
            .filter(|_| block.get("name").and_then(Value::as_str) == Some("Skill"));
        if let Some(name) = named {
            let skill = if name_ok(name) { name } else { "project" };
            skill.clone_into(&mut self.skill);
            self.out.skills.push((ts, self.skill.clone()));
        }
    }

    fn tool_result(&mut self, block: &Map<String, Value>, id: &str, ts: i64) {
        let Some((used, key)) = self.uses.remove(id) else {
            return;
        };
        self.out.pairs += 1;
        let Some(key) = key else {
            return;
        };
        let errored = block.get("is_error") == Some(&Value::Bool(true));
        let total = self.total(&key, ts);
        total.ms += busy_ms(used, ts);
        total.ts = total.ts.max(ts);
        total.errors += i64::from(errored);
        if errored {
            self.failed.insert(id.to_owned());
        }
    }

    fn total(&mut self, key: &str, ts: i64) -> &mut Total {
        self.out.totals.entry(key.to_owned()).or_insert(Total {
            ms: 0,
            errors: 0,
            ts,
            retries: 0,
        })
    }
}

/// `cwd == root or cwd.startswith(root + "/")`.
fn in_root(cwd: &str, root: &str) -> bool {
    cwd == root
        || cwd
            .strip_prefix(root)
            .is_some_and(|rest| rest.starts_with(std::path::is_separator))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn rec(kind: &str, ts: &str, block: &Value) -> Option<Value> {
        let record = json!({"type": kind, "timestamp": ts, "cwd": "/r",
                            "message": {"content": [block]}});
        Some(record).filter(Value::is_object)
    }

    #[test]
    fn a_paired_call_adds_its_busy_time_and_an_error() {
        let records = [
            rec(
                "assistant",
                "2026-01-01T10:00:00Z",
                &json!({"type": "tool_use", "id": "a", "name": "Read", "input": {}}),
            ),
            rec(
                "user",
                "2026-01-01T10:00:02.500Z",
                &json!({"type": "tool_result", "tool_use_id": "a", "is_error": true}),
            ),
        ];
        let out = scan(&records, &["/r".to_owned()], "project");
        let total = out.totals.get("project|Read").expect("a total");
        assert_eq!(
            (total.ms, total.errors, out.pairs, out.counted),
            (2500, 1, 1, 0)
        );
    }

    #[test]
    fn records_split_on_every_newline_style_and_decode_lossily() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("t.jsonl");
        let bytes = b"{\"a\":1}\r\n\n  \n{\"b\":2}\r{\"c\":\"\xff\"}\nnot json\n[3]";
        std::fs::write(&path, bytes).expect("write");
        let got = read_records(&path).expect("read");
        assert_eq!(
            got,
            vec![
                Some(json!({"a": 1})),
                Some(json!({"b": 2})),
                Some(json!({"c": "\u{fffd}"})),
                None,
                Some(json!([3])),
            ]
        );
    }

    #[test]
    fn a_record_of_an_unknown_shape_is_counted() {
        let records = [None, Some(json!({"type": "user"})), Some(json!([1]))];
        assert_eq!(scan(&records, &[], "project").counted, 3);
    }

    #[test]
    fn a_root_matches_itself_and_its_children_only() {
        assert!(in_root("/r", "/r") && in_root("/r/x", "/r"));
        assert!(!in_root("/rx", "/r"));
    }
}
