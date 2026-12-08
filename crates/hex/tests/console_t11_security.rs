//! Security tests of the diagram pipeline from `adr_0035`: the hostile corpus
//! through preflight, the reader and the checks, against the outcome table in
//! `fixtures/t11/hostile/outcomes.toml`.
//!
//! Contracts: C-3526.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use hex::console::diagram::model::{Outline, RefusalKind};
use hex::console::diagram::{self, preflight, reader};
use serde::Deserialize;

#[derive(Deserialize)]
struct Table {
    case: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    file: String,
    outcome: String,
    kind: Option<String>,
    line: Option<u32>,
    reason: Option<String>,
    family: Option<String>,
    keeps: Option<Vec<String>>,
}

fn tests_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn table() -> Vec<Case> {
    let path = tests_dir().join("fixtures/t11/hostile/outcomes.toml");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    toml::from_str::<Table>(&text)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .case
}

fn source(name: &str) -> String {
    let path = tests_dir().join("fixtures/diagrams/hostile").join(name);
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    String::from_utf8(bytes).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Every label text an outline carries: node lines, participants, messages.
fn label_texts(outline: &Outline) -> Vec<&str> {
    let mut texts: Vec<&str> = Vec::new();
    texts.extend(
        outline
            .nodes
            .iter()
            .flat_map(|n| n.label.iter().map(String::as_str)),
    );
    texts.extend(outline.participants.iter().map(|p| p.label.as_str()));
    texts.extend(outline.messages.iter().map(|m| m.text.as_str()));
    texts.extend(outline.edges.iter().filter_map(|e| e.label.as_deref()));
    texts.extend(outline.groups.iter().map(|g| g.title.as_str()));
    texts
}

/// The corpus is the 99 files of `hostile/`, each with one table row: the 30
/// of the size, byte and GHSA classes and the 69 gate cases of the three
/// reviews of the reader (`r1-`, `r2-`, `r3-`).
#[test]
fn the_table_names_every_hostile_fixture_once() {
    let dir = tests_dir().join("fixtures/diagrams/hostile");
    let on_disk: BTreeSet<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|entry| {
            entry
                .expect("a hostile directory entry reads")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let rows = table();
    let named: BTreeSet<String> = rows.iter().map(|c| c.file.clone()).collect();
    assert_eq!(rows.len(), named.len(), "a file has two rows");
    assert_eq!(on_disk, named);
    assert_eq!(rows.len(), 99);
}

/// S-3526, preflight and reader half: each hostile file ends as its row says.
/// A refusal has its gate, its reason and its line; a source that draws is
/// within the caps (the checks find nothing) and keeps its label text as
/// written, for the block to escape.
#[test]
fn ghsa_and_hostile_corpus() {
    let mut misses = Vec::new();
    for case in table() {
        let name = case.file.as_str();
        let text = source(name);
        let refusals = diagram::lint(&text);
        match case.outcome.as_str() {
            "refused" => {
                let Some(refusal) = refusals.first() else {
                    misses.push(format!("{name}: the console accepts it"));
                    continue;
                };
                let kind = match refusal.kind {
                    RefusalKind::Gate => "gate",
                    RefusalKind::Size => "size",
                    RefusalKind::Unsupported => "unsupported",
                };
                let reason = case.reason.as_deref().unwrap_or_default();
                assert!(!reason.is_empty(), "{name}: a refused row needs a reason");
                if Some(kind) != case.kind.as_deref()
                    || refusal.line != case.line
                    || !refusal.what.contains(reason)
                {
                    misses.push(format!("{name}: {refusal:?}"));
                }
            }
            "outline" => {
                if !refusals.is_empty() {
                    misses.push(format!("{name}: {refusals:?}"));
                    continue;
                }
                let preflighted = preflight::preflight(&text).expect(name);
                let outline = reader::read(&preflighted);
                let family = format!("{:?}", outline.family).to_lowercase();
                if Some(family.as_str()) != case.family.as_deref() {
                    misses.push(format!("{name}: family {family}"));
                }
                let texts = label_texts(&outline);
                for keep in case.keeps.iter().flatten() {
                    if !texts.contains(&keep.as_str()) {
                        misses.push(format!("{name}: {keep:?} not in {texts:?}"));
                    }
                }
            }
            other => misses.push(format!("{name}: outcome {other:?}")),
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// S-3526: each hostile file is judged within 100 ms and never panics.
#[test]
fn timing_hostile_corpus() {
    for case in table() {
        let text = source(&case.file);
        let start = Instant::now();
        let _ = diagram::lint(&text);
        let spent = start.elapsed();
        assert!(
            spent <= Duration::from_millis(100),
            "{}: {spent:?}",
            case.file
        );
    }
}

/// Every source of the hostile corpus, the fuzz corpus and the fixtures,
/// each once, as `(name, path)` in a fixed order.
fn differential_sources() -> Vec<(String, PathBuf)> {
    let tests = tests_dir();
    let mut dirs =
        vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fuzz/corpus/diagram_source")];
    for dir in [
        "diagrams/hostile",
        "diagrams/docs",
        "diagrams/note",
        "diagrams/repo",
        "t11/at-cap",
    ] {
        dirs.push(tests.join("fixtures").join(dir));
    }
    let mut seen: BTreeSet<Vec<u8>> = BTreeSet::new();
    let mut sources = Vec::new();
    for dir in dirs {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .map(|entry| {
                entry
                    .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
                    .path()
            })
            .filter(|path| path.is_file())
            .collect();
        paths.sort();
        for path in paths {
            if seen
                .insert(std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
            {
                let name = path
                    .strip_prefix(&tests)
                    .or_else(|_| path.strip_prefix(env!("CARGO_MANIFEST_DIR")));
                sources.push((name.unwrap_or(&path).display().to_string(), path));
            }
        }
    }
    sources
}

/// Mermaid's verdict on each path, one row each, from `oracle/parse.mjs`.
/// `None`, with a message, without `node` or the package's `node_modules`;
/// `HEX_T11_ORACLE_REQUIRED=1`, as in CI, fails that instead.
fn parse_rows(paths: &[&PathBuf]) -> Option<Vec<serde_json::Value>> {
    #[cfg(unix)]
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hex-ui/oracle");
    let required = std::env::var("HEX_T11_ORACLE_REQUIRED").is_ok_and(|value| value == "1");
    let skip = |why: String| {
        assert!(!required, "HEX_T11_ORACLE_REQUIRED=1, but {why}");
        eprintln!("oracle_differential skipped: {why}");
        None
    };
    if !dir.join("node_modules/mermaid").is_dir() {
        return skip(format!(
            "{} has no node_modules: run `npm ci` there",
            dir.display()
        ));
    }
    // A list file keeps the command line short: the corpus is hundreds of paths.
    let list = std::env::temp_dir().join(format!("hex-t11-oracle-{}.list", std::process::id()));
    let lines: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
    std::fs::write(&list, lines.join("\n")).unwrap_or_else(|e| panic!("{}: {e}", list.display()));
    // Its own process group, so a timeout kills parse.mjs's per-source children too.
    let mut command = Command::new("node");
    command
        .arg(dir.join("parse.mjs"))
        .arg("--list")
        .arg(&list)
        .args(["--jobs", "4"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    command.process_group(0);
    let child = command.spawn();
    let child = match child {
        Ok(child) => child,
        Err(e) => {
            let _ = std::fs::remove_file(&list);
            return skip(format!("`node` does not start: {e}"));
        }
    };
    // A Mermaid hang stalls the suite: the wait is bounded and the child
    // killed with its process group; each source also has parse.mjs's own timeout.
    let pid = child.id().to_string();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || sender.send(child.wait_with_output()));
    let waited = receiver.recv_timeout(Duration::from_secs(600));
    let _ = std::fs::remove_file(&list);
    let Ok(waited) = waited else {
        #[cfg(unix)]
        let kill = Command::new("kill")
            .args(["-9", "--", &format!("-{pid}")])
            .status();
        // `/T` ends the tree, as the process group does on unix.
        #[cfg(not(unix))]
        let kill = Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid])
            .status();
        panic!("parse.mjs ran past 600 s; killed group {pid}: {kill:?}");
    };
    let output = waited.unwrap_or_else(|e| panic!("parse.mjs: {e}"));
    assert!(
        output.status.success(),
        "parse.mjs: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Some(serde_json::from_slice(&output.stdout).unwrap_or_else(|e| panic!("parse.mjs: {e}")))
}

/// S-3527: wherever Mermaid draws a source with a link, a click, styling, a
/// `classDef`, a class other than `human` and `agent`, or config, the
/// console refuses it with a gate. Skips without `node`.
///
/// The oracle flags only sequence actors among sequence colours, so `rect
/// rgb(...)` and `box <colour>` fills are not covered here: the ADR table
/// accepts them by design.
#[test]
fn oracle_differential() {
    let sources = differential_sources();
    let paths: Vec<&PathBuf> = sources.iter().map(|(_, path)| path).collect();
    let Some(rows) = parse_rows(&paths) else {
        return;
    };
    assert_eq!(rows.len(), sources.len());
    // parse.mjs turns a timeout or a crashed child into a rejected row.
    let broken: Vec<String> = rows
        .iter()
        .filter_map(|row| row["error"].as_str())
        .filter(|e| e.starts_with("timeout") || e.starts_with("child failed"))
        .map(str::to_owned)
        .collect();
    assert!(broken.is_empty(), "the oracle did not judge: {broken:?}");
    let flags = [
        "has_link",
        "has_click",
        "has_style",
        "has_classdef",
        "has_class_assignment",
        "has_config",
    ];
    let (mut accepted, mut applied) = (0, 0);
    let mut misses = Vec::new();
    for ((name, path), row) in sources.iter().zip(&rows) {
        if row["accepted"] != true {
            continue;
        }
        accepted += 1;
        let seen: Vec<&str> = flags.into_iter().filter(|f| row[*f] == true).collect();
        if seen.is_empty() {
            continue;
        }
        applied += 1;
        let text =
            String::from_utf8_lossy(&std::fs::read(path).expect("a source reads")).into_owned();
        if !diagram::lint(&text)
            .iter()
            .any(|r| r.kind == RefusalKind::Gate)
        {
            misses.push(format!(
                "{name}: Mermaid yields {seen:?}, the console draws it"
            ));
        }
    }
    // 277 sources, 264 accepted today: a floor against a vacuous pass.
    assert!(sources.len() >= 270, "{} sources", sources.len());
    assert!(accepted >= 250, "only {accepted} accepted");
    eprintln!(
        "oracle_differential: {} sources, {accepted} accepted, {applied} with a flag",
        sources.len()
    );
    assert!(
        misses.is_empty(),
        "{}:\n{}",
        misses.len(),
        misses.join("\n")
    );
}

/// Regression guard for the entity guard already in `state()`: the declaration takes `#name;` for an entity, as
/// the statement reader does, never for a comment: the rest of the line stays
/// unread and the gates see it.
#[test]
fn state_declaration_entity_code_starts_no_comment() {
    for text in [
        "stateDiagram-v2\nstate A #hello; B:::evil\n",
        "stateDiagram-v2\nstate A #hello; B --> C:::evil\n",
    ] {
        let preflighted = preflight::preflight(text).expect(text);
        let unread: Vec<u32> = reader::read(&preflighted)
            .unread
            .iter()
            .map(|u| u.line)
            .collect();
        assert_eq!(unread, [2], "{text:?}");
        let found = diagram::lint(text);
        assert!(
            found
                .iter()
                .any(|r| r.kind == RefusalKind::Gate && r.line == Some(2)),
            "{text:?}: {found:?}"
        );
    }
    // A plain `#` after the name is still a comment.
    let plain = "stateDiagram-v2\nstate A # hello B:::evil\n";
    assert_eq!(
        diagram::lint(plain),
        Vec::<hex::console::diagram::model::Refusal>::new()
    );
}

/// The nesting cap counts subgraphs and the frames the outline carries
/// (C-3514: "3 subgraph levels"); a `rect` or `box` block is never a level, so
/// blocks of those words nest past 3 and draw. Only the node cap bounds them:
/// each `rect` line counts as one unread node, with the two participants, so 98
/// deep draws and 99 deep is refused as `Size` (`CAPS.nodes` is 100, not the
/// 100 and 101 the review named).
#[test]
fn rect_and_box_blocks_are_no_nesting_level() {
    let deep = |word: &str, wrap: usize, inner: &str| {
        let open = format!("{word} rgb(1,2,3)\n").repeat(wrap);
        let close = "end\n".repeat(wrap);
        format!("sequenceDiagram\n{open}A->>B: hi\n{inner}{close}")
    };
    for word in ["rect", "box"] {
        let text = deep(word, 8, "");
        assert_eq!(
            diagram::lint(&text),
            Vec::<hex::console::diagram::model::Refusal>::new(),
            "{word}"
        );
    }
    let at_cap = deep("rect", 98, "");
    assert_eq!(
        diagram::lint(&at_cap),
        Vec::<hex::console::diagram::model::Refusal>::new()
    );
    let over = diagram::lint(&deep("rect", 99, ""));
    assert!(over.iter().any(|r| r.kind == RefusalKind::Size), "{over:?}");
    // A frame inside them is one level whatever surrounds it.
    let text = deep("rect", 8, "loop x\nB->>A: y\nend\n");
    let found = diagram::lint(&text);
    assert_eq!(
        found,
        Vec::<hex::console::diagram::model::Refusal>::new(),
        "{found:?}"
    );
}

/// S-3528: the committed fuzz corpus replays on stable through
/// `diagram::lint`, as the fuzz target does, within the size cap, every file named by its hash and
/// every repository fixture present. No input panics or runs past 100 ms.
/// It calls `diagram::lint` on the lossy text, which is what `fuzz_source`
/// does, so it runs in every build without `test-seams`.
#[test]
fn fuzz_corpus_replay() {
    use sha2::{Digest, Sha256};

    fn sha(bytes: &[u8]) -> String {
        use std::fmt::Write;
        Sha256::digest(bytes)
            .iter()
            .fold(String::new(), |mut out, b| {
                write!(out, "{b:02x}").expect("a String takes a write");
                out
            })
    }

    let corpus = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fuzz/corpus/diagram_source");
    let mut total = 0_u64;
    let mut names = BTreeSet::new();
    for entry in std::fs::read_dir(&corpus).unwrap_or_else(|e| panic!("{}: {e}", corpus.display()))
    {
        let path = entry.expect("a corpus entry reads").path();
        let bytes = std::fs::read(&path).expect("a corpus file reads");
        let name = path
            .file_name()
            .expect("a corpus file has a name")
            .to_string_lossy()
            .into_owned();
        assert_eq!(name, sha(&bytes), "not named by its hash");
        total += bytes.len() as u64;
        names.insert(name);
        let start = Instant::now();
        let _ = diagram::lint(&String::from_utf8_lossy(&bytes));
        let spent = start.elapsed();
        assert!(
            spent <= Duration::from_millis(100),
            "{}: {spent:?}",
            path.display()
        );
    }
    assert!(total <= 2 * 1024 * 1024, "corpus is {total} bytes");

    let fixtures = tests_dir().join("fixtures/diagrams");
    let mut missing = Vec::new();
    let mut seen = 0;
    let mut stack = vec![fixtures];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("a fixture directory reads") {
            let path = entry.expect("a fixture entry reads").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "mmd") {
                seen += 1;
                let hash = sha(&std::fs::read(&path).expect("a fixture reads"));
                if !names.contains(&hash) {
                    missing.push(path.display().to_string());
                }
            }
        }
    }
    // The manifest lists the 197 fixtures, the 30 hostile among them; the table adds the gate cases.
    let manifest = std::fs::read_to_string(tests_dir().join("fixtures/diagrams/MANIFEST.toml"))
        .expect("the manifest reads");
    let listed = manifest
        .lines()
        .filter(|l| l.trim() == "[[diagram]]")
        .count();
    let gate_cases = table()
        .iter()
        .filter(|c| ["r1-", "r2-", "r3-"].iter().any(|p| c.file.starts_with(p)))
        .count();
    assert_eq!(
        seen,
        listed + gate_cases,
        "the manifest's fixtures and the gate cases"
    );
    assert!(missing.is_empty(), "not in the corpus: {missing:?}");
}
