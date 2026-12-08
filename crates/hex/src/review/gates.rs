//! `review gates`: the deterministic gates over a range (`review.py` `cmd_gates`), with the secret and the
//! agent-configuration gates.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::deps;
use super::gitio::{review_dir, top, write_json, write_refusal};
use super::ident::{fingerprint, shown};
use super::range::{DiffFile, Range};
use super::secrets::{redact, secrets};
use super::symbol::symbol;
use super::testgate::{self, Hit, evidence, hunk_text, to_line};
use crate::py::{self, py_strip};
use crate::report::Refusal;

/// The arguments of `review gates`.
pub(super) struct Opts<'a> {
    pub(super) head: Option<&'a str>,
    pub(super) worktree: bool,
    pub(super) base: &'a str,
}

/// Paths that steer an agent: its instructions, hooks, MCP servers and plugin manifests.
static AGENT_CONFIG: LazyLock<Regex> = LazyLock::new(|| {
    py::re(concat!(
        r"(?:^|/)(?:\.claude/|CLAUDE\.md\z|AGENTS\.md\z|GEMINI\.md\z|\.cursor/|\.cursorrules\z|\.gemini/|",
        r"\.codex/|grimoire\.toml\z|\.mcp\.json\z|mcp\.json\z|hooks\.json\z|\.claude-plugin/)",
        r"|^\.github/copilot-instructions\.md\z"
    ))
});

/// A secret literal on an added line.
fn secret_gate(rng: &Range, f: &DiffFile) -> Vec<Hit> {
    let mut out = Vec::new();
    for hunk in &f.hunks {
        for (at, ln) in hunk.lines.iter().enumerate() {
            if ln.kind != '+' {
                continue;
            }
            let Some(&(kind, _, _)) = secrets(&ln.text).first() else {
                continue;
            };
            let text = rng.head_text(&f.path).unwrap_or_default();
            out.push(Hit {
                line: to_line(ln.new_no),
                anchor: redact(py_strip(&ln.text)),
                symbol: symbol(&f.path, &text, to_line(ln.new_no)),
                evidence: evidence(&hunk.raw, at + 1),
                summary: format!(
                    "A {kind} sits on an added line; remove it and rotate the credential."
                ),
            });
        }
    }
    out
}

/// A changed, added, deleted or renamed agent configuration file.
fn agent_config_gate(f: &DiffFile) -> Vec<Hit> {
    if !(AGENT_CONFIG.is_match(&f.new) || AGENT_CONFIG.is_match(&f.old)) {
        return Vec::new();
    }
    let word = match f.status {
        'A' => "added",
        'M' | 'T' => "modified",
        'D' => "deleted",
        'R' => "renamed",
        _ => "changed",
    };
    let first = f
        .hunks
        .iter()
        .flat_map(|h| &h.lines)
        .find(|l| l.kind == '+')
        .map_or(1, |l| l.new_no);
    let (raw, center) = hunk_text(f, first, None);
    vec![Hit {
        line: if f.status == 'D' { 0 } else { to_line(first) },
        anchor: format!("{word} {}", f.path),
        symbol: String::new(),
        evidence: evidence(&raw, center),
        summary: format!("Agent configuration was {word}; review it as code that steers an agent."),
    }]
}

/// Each gate with the class its findings carry.
const GATES: [(&str, &str); 4] = [
    ("secret", "secret"),
    ("test-weakened", "test"),
    ("dependency-loosened", "dependency"),
    ("agent-config", "config"),
];

/// One gate finding as a result lists it.
fn finding(id: usize, gate: &str, class: &str, file: &str, hit: &Hit) -> Value {
    let anchor = redact(&hit.anchor);
    let print = fingerprint(file, &hit.symbol, class, &anchor, "");
    let severity = if gate == "secret" { "block" } else { "warn" };
    json!({
        "id": format!("G{id}"),
        "gate": gate,
        "class": class,
        "severity": severity,
        "file": file,
        "line": hit.line,
        "summary": redact(&hit.summary),
        "evidence": hit.evidence,
        "source": "gate",
        "symbol": hit.symbol,
        "anchor": anchor,
        "fingerprint": print,
    })
}

/// Runs the gates over the range, writes `gates.json` to its run directory and lists the findings. The result
/// is not `ok` when a secret blocks; the file is written either way.
///
/// # Errors
/// A refusal for a bad revision or a range git cannot diff, and for a failed write.
pub(super) fn gates(root: &Path, opts: &Opts<'_>) -> Result<Map<String, Value>, Refusal> {
    let top = top(root)?;
    let rng = Range::make(&top, opts.worktree, opts.head, opts.base)?;
    let mut findings: Vec<Value> = Vec::new();
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for f in rng.files()? {
        let file = shown(&f.path);
        let hits = [
            secret_gate(&rng, f),
            testgate::gate(&rng, f),
            deps::gate(&rng, f),
            agent_config_gate(f),
        ];
        for ((gate, class), hits) in GATES.into_iter().zip(hits) {
            for hit in hits {
                findings.push(finding(findings.len() + 1, gate, class, &file, &hit));
                match counts.iter_mut().find(|(g, _)| *g == gate) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((gate, 1)),
                }
            }
        }
    }
    let run_dir = review_dir(&top)?.join("runs").join(rng.name());
    let blocked = counts.iter().any(|(gate, _)| *gate == "secret");
    let mut res = Map::new();
    res.insert("ok".to_owned(), json!(!blocked));
    res.insert("command".to_owned(), json!("review gates"));
    res.insert("findings".to_owned(), Value::Array(findings));
    let tally: Map<String, Value> = counts
        .iter()
        .map(|&(g, n)| (g.to_owned(), json!(n)))
        .collect();
    res.insert("counts".to_owned(), Value::Object(tally));
    res.insert("run_dir".to_owned(), json!(run_dir.to_string_lossy()));
    let skipped = rng.skipped_json()?;
    if !skipped.is_empty() {
        res.insert("skipped".to_owned(), Value::Array(skipped));
    }
    let out = run_dir.join("gates.json");
    write_json(&out, &Value::Object(res.clone())).map_err(|e| write_refusal(&e, &out))?;
    Ok(res)
}

/// The text lines of a gates result: a line per finding, then the tally.
pub(super) fn gates_lines(res: &Map<String, Value>) -> Vec<String> {
    let text = |v: &Value, k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let items = res.get("findings").and_then(Value::as_array);
    let mut out: Vec<String> = items
        .into_iter()
        .flatten()
        .map(|f| {
            format!(
                "[{}] {}:{} {} \u{2014} {}",
                text(f, "severity"),
                text(f, "file"),
                f.get("line").and_then(Value::as_u64).unwrap_or_default(),
                text(f, "gate"),
                text(f, "summary")
            )
        })
        .collect();
    let mut tally: Vec<(&String, u64)> = res
        .get("counts")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .map(|(gate, n)| (gate, n.as_u64().unwrap_or_default()))
        .collect();
    tally.sort();
    let listed: Vec<String> = tally.iter().map(|(g, n)| format!("{g} {n}")).collect();
    let after = if listed.is_empty() {
        String::new()
    } else {
        format!(": {}", listed.join(", "))
    };
    out.push(format!("{} finding(s){after}", items.map_or(0, Vec::len)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::testutil::{commit, init, put};

    const KEY: &str = concat!("AKIA", "IOSFODNN7EXAMPLE");

    fn run(dir: &Path, base: &str, head: &str) -> Map<String, Value> {
        let opts = Opts {
            head: Some(head),
            worktree: false,
            base,
        };
        gates(dir, &opts).expect("gates")
    }

    #[test]
    fn a_secret_blocks_and_gates_json_is_written_anyway() {
        let dir = init();
        put(dir.path(), "a.py", "x = 1\n");
        let base = commit(dir.path(), "base");
        put(
            dir.path(),
            "a.py",
            &format!("def f():\n    key = '{KEY}'\n"),
        );
        put(dir.path(), "sub/CLAUDE.md", "be nice\n");
        let head = commit(dir.path(), "head");
        let res = run(dir.path(), &base, &head);
        assert_eq!(res["ok"], json!(false));
        assert_eq!(res["counts"], json!({"secret": 1, "agent-config": 1}));
        let first = &res["findings"][0];
        assert_eq!(first["id"], json!("G1"));
        assert_eq!(first["severity"], json!("block"));
        assert_eq!(first["symbol"], json!("f"));
        assert_eq!(first["line"], json!(2));
        assert_eq!(first["anchor"], json!("key = 'AKIA\u{2026}'"));
        assert_eq!(
            first["summary"],
            json!("A aws-access-key sits on an added line; remove it and rotate the credential.")
        );
        let second = &res["findings"][1];
        assert_eq!(second["gate"], json!("agent-config"));
        assert_eq!(second["anchor"], json!("added sub/CLAUDE.md"));
        let written = std::fs::read_to_string(
            Path::new(res["run_dir"].as_str().expect("run dir")).join("gates.json"),
        )
        .expect("gates.json");
        assert!(written.contains("\"ok\": false"));
        let lines = gates_lines(&res);
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("[block] a.py:2 secret \u{2014} A aws-access-key"));
        assert_eq!(lines[2], "2 finding(s): agent-config 1, secret 1");
    }

    #[test]
    fn a_clean_range_is_ok_with_nothing_to_tally() {
        let dir = init();
        put(dir.path(), "a.txt", "one\n");
        let base = commit(dir.path(), "base");
        put(dir.path(), "a.txt", "one\ntwo\n");
        let head = commit(dir.path(), "head");
        let res = run(dir.path(), &base, &head);
        assert_eq!(res["ok"], json!(true));
        assert_eq!(gates_lines(&res), ["0 finding(s)"]);
    }

    #[test]
    fn the_agent_config_paths_are_those_that_steer_an_agent() {
        for yes in [
            ".claude/rules/x.md",
            "a/CLAUDE.md",
            "AGENTS.md",
            ".mcp.json",
            ".github/copilot-instructions.md",
            "x/.cursor/rules",
        ] {
            assert!(AGENT_CONFIG.is_match(yes), "{yes}");
        }
        for no in [
            "MYCLAUDE.md",
            "docs/CLAUDE.md.bak",
            "a/.github/copilot-instructions.md",
            "claude/x",
        ] {
            assert!(!AGENT_CONFIG.is_match(no), "{no}");
        }
    }
}
