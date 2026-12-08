//! Contract tests of the diagram backfill, from `adr_0035` C-3552 and C-008:
//! every tracked Markdown fence with a release 1 header and `render` true
//! carries a caption and a takeaway, the backfill adds no line, and the
//! fixture copies of real records are re-copied from their originals. The
//! frozen list `fixtures/t11/backfill-files.txt` names the files; a
//! `deferred` row waits for an integration commit and no test reads it.
//!
//! Contracts: C-3552, C-008. Scenario: S-3541.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use hex::console::model::Severity;
use hex::console::render::lint;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Done,
    Deferred,
}

struct Row {
    /// `None` for a `live` row: a plan still being executed appends to its log.
    lines: Option<usize>,
    state: State,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The frozen list: path, line count at the base or `live`, state.
fn rows() -> BTreeMap<String, Row> {
    let list = root().join("crates/hex/tests/fixtures/t11/backfill-files.txt");
    let text = fs::read_to_string(&list).unwrap_or_else(|e| panic!("read backfill-files.txt: {e}"));
    parse_rows(&text)
}

fn parse_rows(text: &str) -> BTreeMap<String, Row> {
    let mut rows = BTreeMap::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let mut cols = line.split_whitespace();
        let (path, lines, state) = (cols.next(), cols.next(), cols.next());
        let (Some(path), Some(lines), Some(state)) = (path, lines, state) else {
            panic!("backfill-files.txt row needs path, line count and state: {line}");
        };
        let state = match state {
            "done" => State::Done,
            "deferred" => State::Deferred,
            other => panic!("unknown state {other} in row {line}"),
        };
        let lines = match lines {
            "live" => None,
            n => Some(
                n.parse()
                    .unwrap_or_else(|_| panic!("line count is a number or `live`: {line}")),
            ),
        };
        assert!(
            rows.insert(path.to_owned(), Row { lines, state }).is_none(),
            "duplicate row {path}"
        );
    }
    rows
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("read {path}: {e}"))
}

/// The `diagram-*` errors of the file, as `path:line rule`.
fn diagram_errors(path: &str) -> Vec<String> {
    lint(&read(path))
        .into_iter()
        .filter(|f| f.severity == Severity::Error)
        .filter_map(|f| {
            let rule = f.rule?;
            rule.starts_with("diagram-")
                .then(|| format!("{path}:{} {rule}", f.line))
        })
        .collect()
}

fn done(rows: &BTreeMap<String, Row>) -> impl Iterator<Item = (&String, &Row)> {
    rows.iter().filter(|(_, row)| row.state == State::Done)
}

/// The info strings of the `mermaid` fences of `text`.
fn mermaid_infos(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|l| {
            let t = l.trim_start_matches(' ');
            let info = t.trim_start_matches(['`', '~']);
            let fenced = l.len() - t.len() <= 3 && (t.starts_with("```") || t.starts_with("~~~"));
            (fenced && info.trim_start().starts_with("mermaid")).then_some(info)
        })
        .collect()
}

/// S-3541: a `done` file keeps its line count and has no `diagram-*` error,
/// so the backfill added the attributes to the info line and nothing else.
/// Each `done` file holds a `mermaid` fence and some fence is `render` true,
/// so a broken fence detector cannot pass the row vacuously.
#[test]
fn backfill_line_neutral() {
    let rows = rows();
    let mut bad = Vec::new();
    let mut eligible = 0;
    for (path, row) in done(&rows) {
        let text = read(path);
        let infos = mermaid_infos(&text);
        if infos.is_empty() {
            bad.push(format!("{path}: done row holds no mermaid fence"));
        }
        eligible += infos.iter().filter(|i| !i.contains("render=false")).count();
        let now = read(path).lines().count();
        if let Some(frozen) = row.lines.filter(|&frozen| now != frozen) {
            bad.push(format!("{path}: {now} lines, frozen {frozen}"));
        }
        bad.extend(diagram_errors(path));
    }
    assert!(eligible > 0, "no done row holds a block that draws");
    assert!(
        bad.is_empty(),
        "backfill not line-neutral or incomplete:\n{}",
        bad.join("\n")
    );
}

/// A `live` count parses and skips the count check; any other non-number fails.
#[test]
fn live_row_parses() {
    let rows = parse_rows("a.md live done\nb.md 12 done\n");
    assert_eq!(rows["a.md"].lines, None);
    assert_eq!(rows["b.md"].lines, Some(12));
}

#[test]
#[should_panic(expected = "number or `live`")]
fn malformed_count_fails() {
    parse_rows("a.md lvie done\n");
}

/// C-008: the real records the console fixtures copy, and their copies.
const COPIES: [(&str, &str); 2] = [
    (
        "crates/hex/tests/fixtures/console/.agents/plans/plan_largest_real.md",
        ".agents/plans/plan_adr_0011_nox_adversary.md",
    ),
    (
        "crates/hex/tests/fixtures/console/.agents/plans/plan_reference_real.md",
        ".agents/plans/plan_adr_0013_runtime_contracts.md",
    ),
];

/// C-008: a fixture copy is the backfilled original, byte for byte.
#[test]
fn fixture_copies_match_originals() {
    let stale: Vec<String> = COPIES
        .iter()
        .filter(|(copy, original)| read(copy) != read(original))
        .map(|(copy, original)| format!("{copy} differs from {original}"))
        .collect();
    assert!(
        stale.is_empty(),
        "re-copy from the originals:\n{}",
        stale.join("\n")
    );
}

/// C-3552: the tracked tree. Every tracked Markdown file outside `.claude/`
/// that opens a `mermaid` fence is in the frozen list, and every `done` row
/// is clean. Run with `--ignored` by the pipeline gate and at integration;
/// `deferred` rows are skipped.
#[test]
#[ignore = "whole-tree gate: run with --ignored by the pipeline gate and at integration"]
fn backfill_whole_tree() {
    let listed = Command::new("git")
        .arg("-C")
        .arg(root())
        .args(["ls-files", "*.md", ":!.claude/"])
        .output()
        .expect("run git ls-files");
    assert!(listed.status.success(), "git ls-files failed");
    let rows = rows();
    let mut bad = Vec::new();
    for path in String::from_utf8_lossy(&listed.stdout).lines() {
        let holds_fence = !mermaid_infos(&read(path)).is_empty();
        if holds_fence && !rows.contains_key(path) {
            bad.push(format!(
                "{path}: holds a mermaid fence, not in backfill-files.txt"
            ));
        }
    }
    for (path, _) in done(&rows) {
        bad.extend(diagram_errors(path));
    }
    assert!(
        bad.is_empty(),
        "whole tree not backfilled:\n{}",
        bad.join("\n")
    );
}
